//! The IME surrounding-text model.
//!
//! A platform input method (Android's `InputConnection`, Windows TSF, IBus, `UITextInput`)
//! keeps its own copy of the text around the caret and edits that copy. [`ImeWindow`] is what
//! the editor hands it: a slice of the document around the primary selection, with the
//! selection and the composing range inside it. When the platform reports a new state,
//! [`ImeWindow::apply`] finds what changed against the window it was given and makes the same
//! edit in the document, wherever in the window it happened. After the caret moves or the text
//! changes some other way, the host captures a new window and sends it (see
//! [`ImeWindow::capture`] and [`ImeWindow::differs`]), so the soft keyboard and the editor
//! stay in step.
//!
//! All offsets in an [`ImeState`] are chars of its `text`. Converting to UTF-16 units, which
//! Android and Windows count in, is the host's job: [`ImeState::to_utf16`] and
//! [`ImeState::from_utf16`] do it.

use std::ops::Range;

use rustaco_core::{Document, Edit, Selection, Selections};
use rustaco_view::View;

use crate::InputController;
use crate::event::Response;

/// Chars of document text handed to the input method on each side of the selection.
pub const DEFAULT_CONTEXT: usize = 512;

/// A text with a selection and a composing range, as an input method sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImeState {
    pub text: String,
    /// Selected chars; empty at the caret.
    pub selection: Range<usize>,
    /// The text the input method is still composing.
    pub composing: Option<Range<usize>>,
}

impl ImeState {
    /// The same state with every offset counted in UTF-16 units: (text, selection, composing).
    pub fn to_utf16(&self) -> (String, Range<usize>, Option<Range<usize>>) {
        let units = |chars: usize| self.text.chars().take(chars).map(char::len_utf16).sum::<usize>();
        let range = |r: &Range<usize>| units(r.start)..units(r.end);
        (self.text.clone(), range(&self.selection), self.composing.as_ref().map(range))
    }

    /// A state from a platform that counts in UTF-16 units. Offsets inside a surrogate pair
    /// round down to the char.
    pub fn from_utf16(text: &str, selection: Range<usize>, composing: Option<Range<usize>>) -> Self {
        let chars = |units: usize| {
            let mut used = 0;
            let mut count = 0;
            for c in text.chars() {
                if used + c.len_utf16() > units {
                    break;
                }
                used += c.len_utf16();
                count += 1;
            }
            count
        };
        let range = |r: &Range<usize>| chars(r.start)..chars(r.end);
        Self { text: text.to_owned(), selection: range(&selection), composing: composing.as_ref().map(range) }
    }
}

/// A piece of the document as the input method has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImeWindow {
    /// Document offset of the first char of the state's text.
    base: usize,
    state: ImeState,
}

/// What [`ImeWindow::apply`] changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    /// The replaced document range and what replaced it; `None` when only the selection moved.
    pub edit: Option<(Range<usize>, String)>,
    /// The selection after the change, in document offsets.
    pub selection: Range<usize>,
    /// The composing range after the change, in document offsets.
    pub composing: Option<Range<usize>>,
}

impl ImeWindow {
    /// The window around the primary selection of `doc`: up to `context` chars on each side,
    /// widened to take in `composing` (document offsets). A window never starts or ends
    /// between the `\r` and `\n` of a line break.
    pub fn capture(doc: &Document, composing: Option<Range<usize>>, context: usize) -> Self {
        let rope = doc.rope();
        let len = rope.len_chars();
        let sel = doc.selections().primary();
        let mut lo = sel.start().saturating_sub(context);
        let mut hi = (sel.end() + context).min(len);
        if let Some(c) = &composing {
            lo = lo.min(c.start);
            hi = hi.max(c.end.min(len));
        }
        let inside_crlf = |at: usize| at > 0 && at < len && rope.char(at - 1) == '\r' && rope.char(at) == '\n';
        if inside_crlf(lo) {
            lo -= 1;
        }
        if inside_crlf(hi) {
            hi += 1;
        }
        let text = rope.slice(lo..hi).to_string();
        let shift = |r: Range<usize>| r.start.saturating_sub(lo).min(hi - lo)..r.end.saturating_sub(lo).min(hi - lo);
        ImeWindow {
            base: lo,
            state: ImeState { text, selection: shift(sel.start()..sel.end()), composing: composing.map(shift) },
        }
    }

    /// The state to give the input method.
    pub fn state(&self) -> &ImeState {
        &self.state
    }

    /// Document offset of the first char of the window.
    pub fn base(&self) -> usize {
        self.base
    }

    /// Whether the input method's copy is out of date against `current` (a fresh capture):
    /// the text, the selection or the composing range differ, or the window moved.
    pub fn differs(&self, current: &ImeWindow) -> bool {
        self != current
    }

    /// Document offsets of a range of the state.
    pub fn to_document(&self, r: &Range<usize>) -> Range<usize> {
        self.base + r.start..self.base + r.end
    }

    /// The text change from this window's state to `new`: the common prefix and suffix are
    /// kept, the rest is replaced. Returns the replaced range in document offsets and the
    /// new text, or `None` when the text is the same.
    pub fn diff(&self, new: &ImeState) -> Option<(Range<usize>, String)> {
        let old: Vec<char> = self.state.text.chars().collect();
        let new_chars: Vec<char> = new.text.chars().collect();
        let prefix = old.iter().zip(&new_chars).take_while(|(a, b)| a == b).count();
        let max_suffix = old.len().min(new_chars.len()) - prefix;
        let suffix = old.iter().rev().zip(new_chars.iter().rev()).take(max_suffix).take_while(|(a, b)| a == b).count();
        if prefix == old.len() && prefix == new_chars.len() {
            return None;
        }
        let inserted: String = new_chars[prefix..new_chars.len() - suffix].iter().collect();
        Some((self.base + prefix..self.base + old.len() - suffix, inserted))
    }

    /// Makes the document match `new`: the text change from [`diff`](Self::diff), then the
    /// selection. The window is stale afterwards; capture a new one.
    pub fn apply(&self, doc: &mut Document, new: &ImeState) -> Applied {
        let edit = self.diff(new);
        if let Some((range, text)) = &edit {
            doc.editor().apply_edits(vec![Edit::new(range.start, range.end, text.clone())]);
        }
        let len = doc.len_chars();
        let clamp = |r: Range<usize>| (self.base + r.start).min(len)..(self.base + r.end).min(len);
        let selection = clamp(new.selection.clone());
        doc.set_selections(Selections::single(Selection::new(selection.start, selection.end)));
        Applied { edit, selection, composing: new.composing.clone().map(clamp) }
    }
}

impl InputController {
    /// The window to give the platform input method now: around the primary selection, with
    /// the IME composition the controller has in the document marked as composing.
    pub fn ime_window(&self, doc: &Document, context: usize) -> ImeWindow {
        let head = doc.selections().primary().head;
        let composing = (self.preedit_len() > 0 && head >= self.preedit_len()).then(|| head - self.preedit_len()..head);
        ImeWindow::capture(doc, composing, context)
    }

    /// The platform's input method changed its text, selection or composing range: applies
    /// the change to the document and keeps the controller's idea of the composition in step.
    /// Returns a response asking for a redraw; capture a new window for the platform
    /// afterwards.
    pub fn ime_apply(&mut self, doc: &mut Document, view: &mut View, window: &ImeWindow, new: &ImeState) -> Response {
        let applied = window.apply(doc, new);
        // The controller's composition model is "the preedit ends at the caret".
        let preedit = applied
            .composing
            .filter(|c| !c.is_empty() && c.end == doc.selections().primary().head)
            .map_or(0, |c| c.len());
        self.set_preedit(preedit);
        self.reveal(doc, view);
        let mut response = Response::default();
        response.handled = true;
        response.redraw = true;
        response
    }
}

#[cfg(test)]
mod tests {
    use rustaco_core::Platform;
    use rustaco_view::Metrics;

    use super::*;

    fn doc(text: &str, anchor: usize, head: usize) -> Document {
        let mut d = Document::new(text);
        d.set_selections(Selections::single(Selection::new(anchor, head)));
        d
    }

    fn state(text: &str, sel: Range<usize>) -> ImeState {
        ImeState { text: text.to_owned(), selection: sel, composing: None }
    }

    #[test]
    fn capture_takes_text_around_the_selection() {
        let d = doc("0123456789", 4, 6);
        let w = ImeWindow::capture(&d, None, 3);
        assert_eq!(w.base(), 1);
        assert_eq!(w.state().text, "12345678");
        assert_eq!(w.state().selection, 3..5);
        let whole = ImeWindow::capture(&d, None, DEFAULT_CONTEXT);
        assert_eq!((whole.base(), whole.state().text.as_str()), (0, "0123456789"));
    }

    #[test]
    fn capture_widens_to_the_composing_range_and_keeps_crlf_pairs() {
        let d = doc("ab\r\ncd\r\nef", 9, 9);
        let w = ImeWindow::capture(&d, Some(0..2), 1);
        assert_eq!(w.base(), 0);
        assert_eq!(w.state().composing, Some(0..2));
        // A window edge between \r and \n moves out to include the pair.
        let d = doc("ab\r\ncd", 5, 5);
        let w = ImeWindow::capture(&d, None, 2);
        assert_eq!(w.state().text, "\r\ncd");
        assert_eq!(w.base(), 2);
    }

    #[test]
    fn diff_finds_the_change_anywhere_in_the_window() {
        let d = doc("hello world", 5, 5);
        let w = ImeWindow::capture(&d, None, 100);
        // Typing at the caret.
        assert_eq!(w.diff(&state("hello, world", 6..6)), Some((5..5, ",".to_owned())));
        // Backspace.
        assert_eq!(w.diff(&state("hell world", 4..4)), Some((4..5, String::new())));
        // A suggestion replacing a word in the middle.
        assert_eq!(w.diff(&state("hi world", 2..2)), Some((1..5, "i".to_owned())));
        // Repeated chars: "aa" -> "a" removes one of them.
        let d = doc("aa", 2, 2);
        let w = ImeWindow::capture(&d, None, 100);
        let (range, text) = w.diff(&state("a", 1..1)).unwrap();
        assert_eq!((range.len(), text.as_str()), (1, ""));
        // Same text: no edit.
        assert_eq!(w.diff(&state("aa", 0..0)), None);
    }

    #[test]
    fn apply_edits_the_document_and_moves_the_selection() {
        let mut d = doc("fn main() {}", 12, 12);
        let w = ImeWindow::capture(&d, None, 4);
        assert_eq!(w.base(), 8);
        // The keyboard inserts a char before "{}" : window text is ") {}" .
        let applied = w.apply(&mut d, &state(") x{}", 4..4));
        assert_eq!(d.text(), "fn main() x{}");
        assert_eq!(applied.edit, Some((10..10, "x".to_owned())));
        assert_eq!(d.selections().primary().head, 12);
        // A selection-only change moves the caret without an edit.
        let w = ImeWindow::capture(&d, None, 100);
        let applied = w.apply(&mut d, &state("fn main() x{}", 3..7));
        assert_eq!(applied.edit, None);
        let s = d.selections().primary();
        assert_eq!((s.start(), s.end()), (3, 7));
    }

    #[test]
    fn the_window_goes_stale_when_the_caret_moves() {
        let mut d = doc("one two three", 3, 3);
        let sent = ImeWindow::capture(&d, None, 100);
        assert!(!sent.differs(&ImeWindow::capture(&d, None, 100)));
        d.set_selections(Selections::single(Selection::cursor(7)));
        assert!(sent.differs(&ImeWindow::capture(&d, None, 100)));
        // The platform edits against the new window, not the old one.
        let fresh = ImeWindow::capture(&d, None, 100);
        fresh.apply(&mut d, &state("one two! three", 8..8));
        assert_eq!(d.text(), "one two! three");
    }

    #[test]
    fn utf16_offsets_convert_both_ways() {
        let s = ImeState { text: "a😀b".into(), selection: 2..3, composing: Some(1..2) };
        let (text, sel, comp) = s.to_utf16();
        assert_eq!((text.as_str(), sel, comp), ("a😀b", 3..4, Some(1..3)));
        let back = ImeState::from_utf16("a😀b", 3..4, Some(1..3));
        assert_eq!(back, s);
        // Inside a surrogate pair rounds down.
        assert_eq!(ImeState::from_utf16("a😀b", 2..2, None).selection, 1..1);
    }

    #[test]
    fn a_soft_keyboard_stays_in_step_through_caret_moves() {
        use crate::event::{InputEvent, TouchEvent, TouchPhase};
        use std::time::Duration;
        let mut d = Document::new("let a = 1;\nlet b = 2;\n");
        let mut v = View::new(Metrics::new(8.0, 16.0), 400.0, 160.0);
        let mut c = InputController::new(Platform::Windows);
        let gutter = v.layout(d.model(), d.selections(), &rustaco_view::Plain).gutter_width;
        // The keyboard starts with the window at the caret (offset 0).
        let sent = c.ime_window(&d, 100);
        c.ime_apply(&mut d, &mut v, &sent, &state(&format!("x{}", sent.state().text), 1..1));
        assert_eq!(d.text(), "xlet a = 1;\nlet b = 2;\n");
        // The user taps in the second line: the caret moves under the keyboard.
        let tap = |phase, t| {
            InputEvent::Touch(TouchEvent {
                id: 1,
                phase,
                x: gutter + 1.0,
                y: 16.0 + 8.0,
                time: Duration::from_millis(t),
            })
        };
        c.handle(&mut d, &mut v, tap(TouchPhase::Start, 0));
        c.handle(&mut d, &mut v, tap(TouchPhase::End, 30));
        let current = c.ime_window(&d, 100);
        assert!(sent.differs(&current), "the old window must be replaced after the caret moved");
        // Typing "y" with the new window lands at the tapped caret, not at the old one.
        let mut next = current.state().clone();
        let at = next.selection.start;
        let byte = next.text.char_indices().nth(at).map_or(next.text.len(), |(b, _)| b);
        next.text.insert(byte, 'y');
        next.selection = at + 1..at + 1;
        c.ime_apply(&mut d, &mut v, &current, &next);
        assert_eq!(d.text(), "xlet a = 1;\nylet b = 2;\n");
    }

    #[test]
    fn composition_is_tracked_through_ime_apply() {
        let mut d = Document::new("");
        let mut v = View::new(Metrics::new(8.0, 16.0), 400.0, 160.0);
        let mut c = InputController::new(Platform::Windows);
        let w = c.ime_window(&d, 100);
        let mut s = state("he", 2..2);
        s.composing = Some(0..2);
        c.ime_apply(&mut d, &mut v, &w, &s);
        assert_eq!((d.text().as_str(), c.preedit_len()), ("he", 2));
        // The window now reports the composition, and a replacement of it works.
        let w = c.ime_window(&d, 100);
        assert_eq!(w.state().composing, Some(0..2));
        let mut s = state("hello", 5..5);
        s.composing = None;
        c.ime_apply(&mut d, &mut v, &w, &s);
        assert_eq!((d.text().as_str(), c.preedit_len()), ("hello", 0));
    }
}
