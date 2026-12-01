//! The input controller: what a text area does with keys, text, IME, mouse and wheel.

use std::collections::HashMap;
use std::time::Duration;

use rustaco_core::{Document, Keymap, Platform, Resolved, Selection, Selections, default_keymap, word_at};
use rustaco_view::View;

use crate::event::{Button, ImeEvent, InputEvent, KeyEvent, PointerEvent, PointerKind, Response, WheelEvent};
use crate::touch::{TouchConfig, TouchState};

/// Two clicks within this time at the same spot count as a double click.
const MULTI_CLICK: Duration = Duration::from_millis(400);

/// The platform this build runs on, for the default keymap.
pub fn host_platform() -> Platform {
    if cfg!(target_os = "macos") {
        Platform::Mac
    } else if cfg!(target_os = "linux") {
        Platform::Linux
    } else {
        Platform::Windows
    }
}

/// Turns normalized events into edits and cursor moves on a [`Document`] and scrolling on
/// its [`View`]. It owns the interaction state (keymap chords, the drag, click counting, the
/// IME composition, the touch gesture) and none of the text: the host passes the document
/// and the view with every call, so one controller serves whichever buffer has focus.
pub struct InputController {
    keymap: Keymap,
    platform: Platform,
    context: HashMap<String, bool>,
    drag: Option<usize>,
    last_click: Option<(Duration, usize, u32)>,
    /// Chars of the IME preedit text in the document, ahead of the caret.
    preedit: usize,
    pub(crate) touch: TouchState,
    pub(crate) touch_config: TouchConfig,
}

impl InputController {
    /// A controller with the default keymap of `platform`.
    pub fn new(platform: Platform) -> Self {
        Self::with_keymap(platform, default_keymap(platform))
    }

    pub fn with_keymap(platform: Platform, keymap: Keymap) -> Self {
        Self {
            keymap,
            platform,
            context: HashMap::new(),
            drag: None,
            last_click: None,
            preedit: 0,
            touch: TouchState::default(),
            touch_config: TouchConfig::default(),
        }
    }

    pub fn platform(&self) -> Platform {
        self.platform
    }

    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
    }

    /// Sets a `when` clause variable the host owns (`suggestWidgetVisible`, `findWidgetVisible`).
    /// The editor's own (`editorHasSelection`, `editorHasMultipleSelections`, `editorTextFocus`,
    /// `inSnippetMode`) are computed for every key.
    pub fn set_context(&mut self, name: &str, value: bool) {
        self.context.insert(name.to_owned(), value);
    }

    pub fn touch_config(&self) -> &TouchConfig {
        &self.touch_config
    }

    pub fn set_touch_config(&mut self, config: TouchConfig) {
        self.touch_config = config;
    }

    /// Chars of IME composition text currently in the document.
    pub fn preedit_len(&self) -> usize {
        self.preedit
    }

    /// Handles one event.
    pub fn handle(&mut self, doc: &mut Document, view: &mut View, event: InputEvent) -> Response {
        match event {
            InputEvent::Key(key) => self.key_down(doc, view, &key),
            InputEvent::Text(text) => {
                self.touch.touch_ui = false;
                self.insert_text(doc, view, &text);
                Response { handled: true, redraw: true, ..Response::default() }
            }
            InputEvent::Ime(ime) => {
                self.touch.touch_ui = false;
                match ime {
                    ImeEvent::Preedit { text, .. } => self.ime_preedit(doc, view, &text),
                    ImeEvent::Commit(text) => self.ime_commit(doc, view, &text),
                    ImeEvent::Disabled => self.ime_preedit(doc, view, ""),
                }
                Response { handled: true, redraw: true, ..Response::default() }
            }
            InputEvent::Pointer(p) => self.pointer(doc, view, p),
            InputEvent::Touch(t) => self.touch_event(doc, view, t),
            InputEvent::Wheel(w) => self.wheel(doc, view, w),
        }
    }

    /// A key went down. Clipboard keys do not touch the clipboard: the response carries the
    /// copied text, or asks for a paste.
    pub fn key_down(&mut self, doc: &mut Document, view: &mut View, key: &KeyEvent) -> Response {
        self.touch.touch_ui = false;
        let mut response = Response::default();
        let press = key.press();
        let clipboard_key = if self.platform == Platform::Mac { press.meta } else { press.ctrl };
        // The older clipboard keys of Windows and Linux: Shift+Delete cuts, Ctrl+Insert copies,
        // Shift+Insert pastes.
        let alias = if self.platform == Platform::Mac || press.alt || press.meta {
            None
        } else {
            match (press.key.as_str(), press.ctrl, press.shift) {
                ("delete", false, true) => Some("x"),
                ("insert", true, false) => Some("c"),
                ("insert", false, true) => Some("v"),
                _ => None,
            }
        };
        let direct = (clipboard_key && !press.alt && !press.shift).then_some(press.key.as_str());
        let clipboard_command = direct.filter(|k| matches!(*k, "c" | "x" | "v")).or(alias);
        if let Some(command) = clipboard_command {
            match command {
                "c" => {
                    response.handled = true;
                    response.copy = Some(self.copy(doc));
                    return response;
                }
                "x" => {
                    response.handled = true;
                    response.copy = Some(self.cut(doc, view));
                    response.redraw = true;
                    return response;
                }
                "v" => {
                    response.handled = true;
                    response.paste = true;
                    return response;
                }
                _ => {}
            }
        }
        let mut context = self.context.clone();
        context.extend([
            ("editorHasSelection".to_owned(), doc.selections().iter().any(|s| !s.is_empty())),
            ("editorHasMultipleSelections".to_owned(), doc.selections().len() > 1),
            ("editorTextFocus".to_owned(), true),
            ("inSnippetMode".to_owned(), doc.editor().snippet().is_some()),
        ]);
        match self.keymap.resolve(&press, &context) {
            Resolved::Command(command) => {
                self.run_command(doc, view, &command);
                response.handled = true;
                response.redraw = true;
            }
            Resolved::Pending => response.handled = true,
            Resolved::Unbound => {
                if let Some(t) = key.text.as_deref().filter(|t| !t.is_empty() && !t.chars().any(char::is_control)) {
                    self.insert_text(doc, view, t);
                    response.handled = true;
                    response.redraw = true;
                }
            }
        }
        response
    }

    /// Runs a command by id; page moves and vertical moves go through the view so they step
    /// over folds and wrapped rows.
    pub fn run_command(&mut self, doc: &mut Document, view: &mut View, command: &str) -> bool {
        view.sync(doc.model());
        let page = view.page_rows() as isize;
        let vertical = match command {
            "cursorUp" => Some((-1, false)),
            "cursorUpSelect" => Some((-1, true)),
            "cursorDown" => Some((1, false)),
            "cursorDownSelect" => Some((1, true)),
            "cursorPageUp" => Some((-page, false)),
            "cursorPageUpSelect" => Some((-page, true)),
            "cursorPageDown" => Some((page, false)),
            "cursorPageDownSelect" => Some((page, true)),
            _ => None,
        };
        let handled = match vertical {
            Some((lines, extend)) => {
                let rope = doc.rope().clone();
                let targets: Vec<(usize, Option<usize>)> = doc
                    .selections()
                    .iter()
                    .map(|s| view.vertical_target(&rope, s.head, s.goal_column, lines))
                    .collect();
                let mut it = targets.into_iter();
                doc.editor().move_heads(extend, |_, s| it.next().unwrap_or((s.head, s.goal_column)));
                true
            }
            None => doc.editor().run(command),
        };
        self.reveal(doc, view);
        handled
    }

    /// Types `text` at every cursor (one char goes through auto-closing pairs).
    pub fn insert_text(&mut self, doc: &mut Document, view: &mut View, text: &str) {
        let mut chars = text.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => doc.editor().type_char(c),
            (Some(_), Some(_)) => doc.insert(text),
            _ => return,
        }
        self.reveal(doc, view);
    }

    /// IME composition text so far (empty when it was cancelled).
    pub fn ime_preedit(&mut self, doc: &mut Document, view: &mut View, text: &str) {
        doc.editor().compose(self.preedit, text);
        self.preedit = text.chars().count();
        self.reveal(doc, view);
    }

    /// IME committed `text`, replacing the composition.
    pub fn ime_commit(&mut self, doc: &mut Document, view: &mut View, text: &str) {
        doc.editor().compose(self.preedit, text);
        self.preedit = 0;
        self.reveal(doc, view);
    }

    /// Records that the composition's length changed from outside (see
    /// [`ime_apply`](Self::ime_apply)).
    pub(crate) fn set_preedit(&mut self, chars: usize) {
        self.preedit = chars;
    }

    /// Scrolls the primary caret into view after a change.
    pub fn reveal(&mut self, doc: &Document, view: &mut View) {
        let head = doc.selections().primary().head;
        view.sync(doc.model());
        view.reveal(doc.rope(), head);
    }

    /// The selected text of every cursor, for the clipboard.
    pub fn copy(&mut self, doc: &mut Document) -> String {
        doc.editor().copy()
    }

    /// Cuts the selection and returns its text for the clipboard.
    pub fn cut(&mut self, doc: &mut Document, view: &mut View) -> String {
        let text = doc.editor().cut();
        self.reveal(doc, view);
        text
    }

    /// Pastes `text` read from the clipboard.
    pub fn paste(&mut self, doc: &mut Document, view: &mut View, text: &str) {
        doc.editor().paste(text);
        self.reveal(doc, view);
    }

    /// A mouse event. Down with the left button: a double click selects a word, a triple
    /// click a line, Shift extends, Alt adds a cursor; moves while the button is down extend
    /// the selection from where it started.
    pub fn pointer(&mut self, doc: &mut Document, view: &mut View, event: PointerEvent) -> Response {
        self.touch.touch_ui = false;
        let mut response = Response::default();
        match event.kind {
            PointerKind::Down(Button::Left) => {
                self.touch.cancel();
                view.sync(doc.model());
                let pos = view.hit_test(doc.rope(), event.x, event.y);
                let clicks = self.count_click(event.time, pos);
                let selection = self.click_selection(doc, pos, clicks, event.modifiers.shift);
                self.select(doc, selection, event.modifiers.alt);
                self.drag = Some(doc.selections().primary().anchor);
                response.handled = true;
                response.redraw = true;
            }
            PointerKind::Move => {
                if let Some(anchor) = self.drag {
                    let pos = view.hit_test(doc.rope(), event.x, event.y);
                    doc.set_selections(Selections::single(Selection::new(anchor, pos)));
                    response.handled = true;
                    response.redraw = true;
                }
            }
            PointerKind::Up(_) => {
                response.handled = self.drag.take().is_some();
            }
            PointerKind::Down(_) => {}
        }
        response
    }

    /// Wheel or trackpad scrolling by logical pixels.
    pub fn wheel(&mut self, doc: &mut Document, view: &mut View, event: WheelEvent) -> Response {
        self.touch.fling = None;
        view.sync(doc.model());
        let rope = doc.rope().clone();
        view.scroll_by(&rope, event.dx, event.dy as f64);
        Response { handled: true, redraw: true, ..Response::default() }
    }

    /// The click count at `pos`: 1 for a fresh click, then 2 and 3, then 1 again.
    pub(crate) fn count_click(&mut self, time: Duration, pos: usize) -> u32 {
        let clicks = match self.last_click {
            Some((t, p, n)) if time.saturating_sub(t) < MULTI_CLICK && p == pos => n % 3 + 1,
            _ => 1,
        };
        self.last_click = Some((time, pos, clicks));
        clicks
    }

    /// The selection a click makes: the caret, a word, a line, or an extension from the
    /// primary anchor.
    pub(crate) fn click_selection(&self, doc: &Document, pos: usize, clicks: u32, extend: bool) -> Selection {
        let rope = doc.rope();
        match clicks {
            2 => {
                let (a, b) = word_at(rope, pos);
                Selection::new(a, b)
            }
            3 => {
                let line = rope.char_to_line(pos);
                Selection::new(rope.line_to_char(line), rope.line_to_char((line + 1).min(rope.len_lines())))
            }
            _ if extend => Selection::new(doc.selections().primary().anchor, pos),
            _ => Selection::cursor(pos),
        }
    }

    /// Makes `selection` the only one, or adds it as a new primary cursor.
    pub(crate) fn select(&mut self, doc: &mut Document, selection: Selection, add: bool) {
        if add {
            let mut ranges = doc.selections().as_slice().to_vec();
            ranges.push(selection);
            let primary = ranges.len() - 1;
            doc.set_selections(Selections::new(ranges, primary));
        } else {
            doc.set_selections(Selections::single(selection));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use rustaco_core::Document;
    use rustaco_view::{Metrics, View};

    use super::*;
    use crate::event::{Modifiers, TouchPhase};

    fn setup(text: &str) -> (InputController, Document, View) {
        let doc = Document::new(text);
        let view = View::new(Metrics::new(8.0, 16.0), 400.0, 160.0);
        (InputController::new(Platform::Windows), doc, view)
    }

    fn key(c: &mut InputController, d: &mut Document, v: &mut View, k: &str, m: Modifiers) -> Response {
        c.key_down(d, v, &KeyEvent::new(k, m))
    }

    fn at(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    fn click(c: &mut InputController, d: &mut Document, v: &mut View, x: f32, y: f32, ms: u64) {
        c.pointer(d, v, PointerEvent::new(PointerKind::Down(Button::Left), x, y, at(ms)));
        c.pointer(d, v, PointerEvent::new(PointerKind::Up(Button::Left), x, y, at(ms + 10)));
    }

    #[test]
    fn typing_inserts_text_and_commands_run() {
        let (mut c, mut d, mut v) = setup("");
        let r = c.key_down(&mut d, &mut v, &KeyEvent::new("a", Modifiers::NONE).with_text("a"));
        assert!(r.handled && r.redraw);
        c.handle(&mut d, &mut v, InputEvent::Text("bc".into()));
        assert_eq!(d.text(), "abc");
        key(&mut c, &mut d, &mut v, "arrowleft", Modifiers::NONE);
        key(&mut c, &mut d, &mut v, "backspace", Modifiers::NONE);
        assert_eq!(d.text(), "ac");
        // An unbound key without text is not handled.
        assert!(!key(&mut c, &mut d, &mut v, "f9", Modifiers::NONE).handled);
    }

    #[test]
    fn the_older_clipboard_keys_copy_cut_and_paste() {
        let (mut c, mut d, mut v) = setup("hello world");
        d.set_selections(Selections::single(Selection::new(0, 5)));
        let r = key(&mut c, &mut d, &mut v, "insert", Modifiers::CTRL);
        assert_eq!(r.copy.as_deref(), Some("hello"));
        assert_eq!(d.text(), "hello world");
        let r = key(&mut c, &mut d, &mut v, "delete", Modifiers::SHIFT);
        assert_eq!(r.copy.as_deref(), Some("hello"));
        assert_eq!(d.text(), " world");
        let r = key(&mut c, &mut d, &mut v, "insert", Modifiers::SHIFT);
        assert!(r.paste);
        // Plain Delete and Insert stay what they were.
        assert!(key(&mut c, &mut d, &mut v, "delete", Modifiers::NONE).copy.is_none());
    }

    #[test]
    fn word_keys_move_select_and_delete_by_words() {
        let (mut c, mut d, mut v) = setup("alpha beta gamma");
        d.set_selections(Selections::single(Selection::cursor(0)));
        key(&mut c, &mut d, &mut v, "delete", Modifiers::CTRL);
        assert_eq!(d.text(), " beta gamma");
        key(&mut c, &mut d, &mut v, "arrowright", Modifiers::CTRL);
        assert_eq!(d.selections().primary().head, 5);
        key(&mut c, &mut d, &mut v, "backspace", Modifiers::CTRL);
        assert_eq!(d.text(), "  gamma");
        key(&mut c, &mut d, &mut v, "home", Modifiers::CTRL);
        assert_eq!(d.selections().primary().head, 0);
        let both = Modifiers { ctrl: true, shift: true, ..Modifiers::NONE };
        key(&mut c, &mut d, &mut v, "arrowright", both);
        let s = d.selections().primary();
        assert_eq!((s.anchor, s.head), (0, 7));
        key(&mut c, &mut d, &mut v, "end", Modifiers::CTRL);
        assert_eq!(d.selections().primary().head, 7);
    }

    #[test]
    fn home_goes_to_the_first_word_and_then_to_the_line_start() {
        let (mut c, mut d, mut v) = setup("    indented");
        d.set_selections(Selections::single(Selection::cursor(12)));
        key(&mut c, &mut d, &mut v, "home", Modifiers::NONE);
        assert_eq!(d.selections().primary().head, 4);
        key(&mut c, &mut d, &mut v, "home", Modifiers::NONE);
        assert_eq!(d.selections().primary().head, 0);
        key(&mut c, &mut d, &mut v, "end", Modifiers::NONE);
        assert_eq!(d.selections().primary().head, 12);
    }

    #[test]
    fn clipboard_keys_return_text_instead_of_touching_the_clipboard() {
        let (mut c, mut d, mut v) = setup("hello world");
        d.set_selections(Selections::single(Selection::new(0, 5)));
        let r = key(&mut c, &mut d, &mut v, "c", Modifiers::CTRL);
        assert_eq!(r.copy.as_deref(), Some("hello"));
        let r = key(&mut c, &mut d, &mut v, "x", Modifiers::CTRL);
        assert_eq!(r.copy.as_deref(), Some("hello"));
        assert_eq!(d.text(), " world");
        let r = key(&mut c, &mut d, &mut v, "v", Modifiers::CTRL);
        assert!(r.paste);
        c.paste(&mut d, &mut v, "big");
        assert_eq!(d.text(), "big world");
    }

    #[test]
    fn page_and_vertical_moves_use_the_view() {
        let text: String = (0..100).map(|i| format!("line {i}\n")).collect();
        let (mut c, mut d, mut v) = setup(&text);
        key(&mut c, &mut d, &mut v, "arrowdown", Modifiers::NONE);
        assert_eq!(d.rope().char_to_line(d.selections().primary().head), 1);
        key(&mut c, &mut d, &mut v, "pagedown", Modifiers::NONE);
        let page = v.page_rows();
        assert_eq!(d.rope().char_to_line(d.selections().primary().head), 1 + page);
        // The caret stayed visible: the view scrolled after the move.
        assert!(v.scroll_top() > 0.0);
        key(&mut c, &mut d, &mut v, "pageup", Modifiers::SHIFT);
        let s = d.selections().primary();
        assert!(!s.is_empty(), "shift+pageup extends the selection");
    }

    #[test]
    fn the_when_context_includes_host_variables() {
        let (mut c, mut d, mut v) = setup("ab");
        // "editorHasSelection" is computed: escape with a selection collapses it.
        d.set_selections(Selections::single(Selection::new(0, 2)));
        key(&mut c, &mut d, &mut v, "escape", Modifiers::NONE);
        assert!(d.selections().primary().is_empty());
        c.set_context("suggestWidgetVisible", true);
        assert_eq!(c.context.get("suggestWidgetVisible"), Some(&true));
    }

    #[test]
    fn ime_preedit_replaces_itself_and_commit_settles() {
        let (mut c, mut d, mut v) = setup("x");
        d.set_selections(Selections::single(Selection::cursor(1)));
        c.handle(&mut d, &mut v, InputEvent::Ime(ImeEvent::Preedit { text: "ni".into(), cursor: None }));
        assert_eq!(d.text(), "xni");
        assert_eq!(c.preedit_len(), 2);
        c.handle(&mut d, &mut v, InputEvent::Ime(ImeEvent::Preedit { text: "ni h".into(), cursor: None }));
        assert_eq!(d.text(), "xni h");
        c.handle(&mut d, &mut v, InputEvent::Ime(ImeEvent::Commit("你好".into())));
        assert_eq!(d.text(), "x你好");
        assert_eq!(c.preedit_len(), 0);
        // A cancelled composition leaves nothing behind.
        c.handle(&mut d, &mut v, InputEvent::Ime(ImeEvent::Preedit { text: "a".into(), cursor: None }));
        c.handle(&mut d, &mut v, InputEvent::Ime(ImeEvent::Disabled));
        assert_eq!(d.text(), "x你好");
    }

    #[test]
    fn click_counting_selects_word_then_line() {
        let (mut c, mut d, mut v) = setup("foo bar\nsecond line");
        // x = 8 px per cell, gutter excluded by hit_test's own geometry: aim inside "foo".
        v.sync(d.model());
        let gutter = v.layout(d.model(), d.selections(), &rustaco_view::Plain).gutter_width;
        let x = gutter + 8.0 * 1.5;
        click(&mut c, &mut d, &mut v, x, 8.0, 0);
        assert!(d.selections().primary().is_empty());
        click(&mut c, &mut d, &mut v, x, 8.0, 100);
        let s = d.selections().primary();
        assert_eq!((s.start(), s.end()), (0, 3));
        click(&mut c, &mut d, &mut v, x, 8.0, 200);
        let s = d.selections().primary();
        assert_eq!((s.start(), s.end()), (0, 8));
        // A fourth quick click starts over; a slow one does too.
        click(&mut c, &mut d, &mut v, x, 8.0, 300);
        assert!(d.selections().primary().is_empty());
        click(&mut c, &mut d, &mut v, x, 8.0, 2000);
        assert!(d.selections().primary().is_empty());
    }

    #[test]
    fn drag_extends_from_the_press_and_alt_adds_a_cursor() {
        let (mut c, mut d, mut v) = setup("abcdefgh");
        let gutter = v.layout(d.model(), d.selections(), &rustaco_view::Plain).gutter_width;
        let x = |col: f32| gutter + col * 8.0 + 1.0;
        c.pointer(&mut d, &mut v, PointerEvent::new(PointerKind::Down(Button::Left), x(1.0), 8.0, at(0)));
        let r = c.pointer(&mut d, &mut v, PointerEvent::new(PointerKind::Move, x(5.0), 8.0, at(10)));
        assert!(r.redraw);
        let s = d.selections().primary();
        assert_eq!((s.start(), s.end()), (1, 5));
        c.pointer(&mut d, &mut v, PointerEvent::new(PointerKind::Up(Button::Left), x(5.0), 8.0, at(20)));
        // Moves after release do nothing.
        assert!(!c.pointer(&mut d, &mut v, PointerEvent::new(PointerKind::Move, x(7.0), 8.0, at(30))).handled);
        let mut press = PointerEvent::new(PointerKind::Down(Button::Left), x(7.0), 8.0, at(1000));
        press.modifiers = Modifiers::ALT;
        c.pointer(&mut d, &mut v, press);
        assert_eq!(d.selections().len(), 2);
    }

    #[test]
    fn wheel_scrolls_and_clamps() {
        let text: String = (0..100).map(|i| format!("{i}\n")).collect();
        let (mut c, mut d, mut v) = setup(&text);
        c.handle(&mut d, &mut v, InputEvent::Wheel(WheelEvent { dx: 0.0, dy: 50.0 }));
        assert_eq!(v.scroll_top(), 50.0);
        c.handle(&mut d, &mut v, InputEvent::Wheel(WheelEvent { dx: 0.0, dy: -500.0 }));
        assert_eq!(v.scroll_top(), 0.0);
    }

    #[test]
    fn typing_scrolls_the_caret_into_view() {
        let text = "x\n".repeat(60);
        let (mut c, mut d, mut v) = setup(&text);
        d.set_selections(Selections::single(Selection::cursor(d.len_chars())));
        c.insert_text(&mut d, &mut v, "end");
        assert!(v.scroll_top() > 0.0);
    }

    #[test]
    fn touch_events_do_not_reach_keys() {
        let (mut c, mut d, mut v) = setup("abc");
        let ev = crate::event::TouchEvent { id: 1, phase: TouchPhase::Cancel, x: 0.0, y: 0.0, time: at(0) };
        assert!(!c.handle(&mut d, &mut v, InputEvent::Touch(ev)).handled);
    }
}
