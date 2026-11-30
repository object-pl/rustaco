//! Touch: tap, drag to scroll with inertia, long press to select a word, selection handles.
//!
//! Everything is driven by event times and by [`InputController::tick`], so a test (or a
//! frontend on its own clock) sees the same result every run. Selection handles are data:
//! [`InputController::handles`] says where to draw them, the frontend draws them, and touches
//! that start on one drag it through the same events.

use std::time::Duration;

use rustaco_core::{Document, Selection, Selections, word_at};
use rustaco_view::View;

use crate::controller::InputController;
use crate::event::{Response, TouchEvent, TouchPhase};

/// Thresholds of the gestures. Distances are logical pixels; make them larger on dense
/// screens by scaling them with the display's density.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct TouchConfig {
    /// A finger that moves further than this from where it landed is a drag, not a tap.
    pub slop: f32,
    /// A finger held still this long selects the word under it.
    pub long_press: Duration,
    /// Taps within this time and twice the slop of each other count as double and triple taps.
    pub multi_tap: Duration,
    /// Radius of a selection handle's touch target.
    pub handle_radius: f32,
    /// Inertia decays like `exp(-t / friction)`, in seconds; a flick travels about
    /// `speed * friction` pixels.
    pub friction: f32,
    /// A flick slower than this (pixels per second) does not coast.
    pub min_fling: f32,
    /// Fastest coast, pixels per second.
    pub max_fling: f32,
    /// A finger that paused this long before lifting does not fling.
    pub fling_window: Duration,
}

impl Default for TouchConfig {
    fn default() -> Self {
        Self {
            slop: 10.0,
            long_press: Duration::from_millis(500),
            multi_tap: Duration::from_millis(300),
            handle_radius: 22.0,
            friction: 0.325,
            min_fling: 40.0,
            max_fling: 8000.0,
            fling_window: Duration::from_millis(100),
        }
    }
}

/// Which handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleKind {
    /// The drop under a bare caret, shown after a tap.
    Caret,
    /// The start of a selection.
    Start,
    /// The end of a selection.
    End,
}

/// A selection handle to draw: its tip is at (`x`, `y`), the bottom edge of the line at
/// that end of the selection, and the grab circle hangs below it.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Handle {
    pub kind: HandleKind,
    /// The char offset the handle marks.
    pub offset: usize,
    pub x: f32,
    pub y: f32,
    pub radius: f32,
}

impl Handle {
    /// Centre of the grab circle.
    pub fn center(&self) -> (f32, f32) {
        (self.x, self.y + self.radius)
    }

    /// Whether a touch at (`x`, `y`) is on the grab circle. The radius is the host's choice
    /// ([`TouchConfig::handle_radius`]); make it large enough for a finger.
    pub fn hit(&self, x: f32, y: f32) -> bool {
        let (cx, cy) = self.center();
        (x - cx).hypot(y - cy) <= self.radius
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Mode {
    /// Down, not moved, not yet long enough for a long press.
    Pending,
    /// Dragging the text.
    Scroll,
    /// A long press selected a word; moving extends the selection by words.
    Select { start: usize, end: usize },
    /// Dragging a handle; `fixed` is the end of the selection that stays.
    Handle { fixed: Option<usize> },
}

#[derive(Clone, Copy, Debug)]
struct Gesture {
    id: u64,
    start: (f32, f32),
    start_time: Duration,
    last: (f32, f32),
    last_time: Duration,
    /// Scroll velocity in pixels per second, as the text moves.
    velocity: (f32, f32),
    mode: Mode,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Fling {
    velocity: (f32, f32),
    last: Duration,
}

/// Touch state inside the controller.
#[derive(Debug, Default)]
pub(crate) struct TouchState {
    gesture: Option<Gesture>,
    pub(crate) fling: Option<Fling>,
    last_tap: Option<(Duration, (f32, f32), u32)>,
    /// The last interaction was a touch: handles are shown.
    pub(crate) touch_ui: bool,
}

impl TouchState {
    /// Drops the gesture in progress and any coasting.
    pub(crate) fn cancel(&mut self) {
        self.gesture = None;
        self.fling = None;
    }
}

impl InputController {
    /// Handles one finger event.
    pub fn touch_event(&mut self, doc: &mut Document, view: &mut View, event: TouchEvent) -> Response {
        let mut response = Response::default();
        match event.phase {
            TouchPhase::Start => {
                if self.touch.gesture.is_some() {
                    return response;
                }
                self.touch.fling = None;
                view.sync(doc.model());
                let mode = self
                    .handles(doc, view)
                    .into_iter()
                    .filter(|h| h.hit(event.x, event.y))
                    .min_by(|a, b| {
                        let d = |h: &Handle| (event.x - h.center().0).hypot(event.y - h.center().1);
                        d(a).total_cmp(&d(b))
                    })
                    .map(|h| {
                        let s = doc.selections().primary();
                        // Dragging the start handle keeps the end fixed, and the other way round;
                        // the caret's handle moves the caret.
                        let fixed = match h.kind {
                            HandleKind::Start => Some(s.end()),
                            HandleKind::End => Some(s.start()),
                            HandleKind::Caret => None,
                        };
                        Mode::Handle { fixed }
                    })
                    .unwrap_or(Mode::Pending);
                self.touch.gesture = Some(Gesture {
                    id: event.id,
                    start: (event.x, event.y),
                    start_time: event.time,
                    last: (event.x, event.y),
                    last_time: event.time,
                    velocity: (0.0, 0.0),
                    mode,
                });
                self.touch.touch_ui = true;
                response.handled = true;
                response.animating = true;
            }
            TouchPhase::Move => {
                let Some(mut g) = self.touch.gesture.filter(|g| g.id == event.id) else { return response };
                response.handled = true;
                response.animating = true;
                let cfg = self.touch_config;
                view.sync(doc.model());
                if g.mode == Mode::Pending && (event.x - g.start.0).hypot(event.y - g.start.1) > cfg.slop {
                    g.mode = Mode::Scroll;
                }
                match g.mode {
                    Mode::Scroll => {
                        let (dx, dy) = (g.last.0 - event.x, g.last.1 - event.y);
                        let rope = doc.rope().clone();
                        view.scroll_by(&rope, dx, dy as f64);
                        let dt = event.time.saturating_sub(g.last_time).as_secs_f32();
                        if dt > 0.0 {
                            // Recent motion counts more than older motion.
                            let (ix, iy) = (dx / dt, dy / dt);
                            g.velocity = (0.2 * g.velocity.0 + 0.8 * ix, 0.2 * g.velocity.1 + 0.8 * iy);
                        }
                        response.redraw = true;
                    }
                    Mode::Select { start, end } => {
                        let pos = view.hit_test(doc.rope(), event.x, event.y);
                        let (a, b) = word_at(doc.rope(), pos);
                        let selection = if pos >= start {
                            Selection::new(start, end.max(b))
                        } else {
                            Selection::new(end, a.min(start))
                        };
                        doc.set_selections(Selections::single(selection));
                        response.redraw = true;
                    }
                    Mode::Handle { fixed } => {
                        // The finger is on the circle below the text: aim at the line above it.
                        let pos = view.hit_test(doc.rope(), event.x, event.y - cfg.handle_radius);
                        let selection = fixed.map_or(Selection::cursor(pos), |f| Selection::new(f, pos));
                        doc.set_selections(Selections::single(selection));
                        response.redraw = true;
                    }
                    Mode::Pending => {}
                }
                // A finger still inside the slop has not started moving the text.
                if g.mode != Mode::Pending {
                    g.last = (event.x, event.y);
                    g.last_time = event.time;
                }
                self.touch.gesture = Some(g);
            }
            TouchPhase::End => {
                let Some(g) = self.touch.gesture.filter(|g| g.id == event.id) else { return response };
                self.touch.gesture = None;
                response.handled = true;
                let cfg = self.touch_config;
                match g.mode {
                    Mode::Pending => {
                        self.tap(doc, view, (event.x, event.y), event.time);
                        response.redraw = true;
                    }
                    Mode::Scroll => {
                        let idle = event.time.saturating_sub(g.last_time);
                        let (vx, vy) = g.velocity;
                        let speed = vx.hypot(vy);
                        if idle <= cfg.fling_window && speed >= cfg.min_fling {
                            let k = (cfg.max_fling / speed).min(1.0);
                            self.touch.fling = Some(Fling { velocity: (vx * k, vy * k), last: event.time });
                            response.animating = true;
                        }
                    }
                    Mode::Select { .. } | Mode::Handle { .. } => response.redraw = true,
                }
            }
            TouchPhase::Cancel => {
                if self.touch.gesture.is_some_and(|g| g.id == event.id) {
                    self.touch.gesture = None;
                    response.handled = true;
                }
            }
        }
        response.animating = response.animating && (self.touch.gesture.is_some() || self.touch.fling.is_some());
        response
    }

    /// Advances time: fires a long press whose time has come and moves a fling. Call it
    /// every frame while a response said `animating`, with the same clock as the events.
    pub fn tick(&mut self, doc: &mut Document, view: &mut View, now: Duration) -> Response {
        let mut response = Response::default();
        let cfg = self.touch_config;
        if let Some(mut g) = self.touch.gesture
            && g.mode == Mode::Pending
            && now.saturating_sub(g.start_time) >= cfg.long_press
        {
            view.sync(doc.model());
            let pos = view.hit_test(doc.rope(), g.start.0, g.start.1);
            let (a, b) = word_at(doc.rope(), pos);
            doc.set_selections(Selections::single(Selection::new(a, b)));
            g.mode = Mode::Select { start: a, end: b };
            self.touch.gesture = Some(g);
            response.long_press = true;
            response.redraw = true;
            response.handled = true;
        }
        if let Some(fling) = self.touch.fling {
            let dt = now.saturating_sub(fling.last).as_secs_f32();
            let decay = (-dt / cfg.friction).exp();
            // The distance covered while the speed decays from v to v * decay.
            let travel = cfg.friction * (1.0 - decay);
            let (vx, vy) = fling.velocity;
            let (top, left) = (view.scroll_top(), view.scroll_left());
            view.sync(doc.model());
            let rope = doc.rope().clone();
            view.scroll_by(&rope, vx * travel, (vy * travel) as f64);
            let moved = view.scroll_top() != top || view.scroll_left() != left;
            let next = (vx * decay, vy * decay);
            self.touch.fling =
                (moved && next.0.hypot(next.1) >= cfg.min_fling).then_some(Fling { velocity: next, last: now });
            response.handled = true;
            response.redraw = true;
        }
        response.animating = self.touch.gesture.is_some() || self.touch.fling.is_some();
        response
    }

    /// A tap: places the caret, or selects a word or a line on the second and third tap.
    fn tap(&mut self, doc: &mut Document, view: &mut View, at: (f32, f32), time: Duration) {
        let cfg = self.touch_config;
        view.sync(doc.model());
        let pos = view.hit_test(doc.rope(), at.0, at.1);
        let taps = match self.touch.last_tap {
            Some((t, p, n))
                if time.saturating_sub(t) < cfg.multi_tap && (at.0 - p.0).hypot(at.1 - p.1) <= cfg.slop * 2.0 =>
            {
                n % 3 + 1
            }
            _ => 1,
        };
        self.touch.last_tap = Some((time, at, taps));
        let selection = self.click_selection(doc, pos, taps, false);
        self.select(doc, selection, false);
    }

    /// The selection handles to draw: a start and an end handle around a selection, or the
    /// caret's handle after a tap. Empty when the last interaction was not a touch, and for
    /// ends that are scrolled out of view.
    pub fn handles(&self, doc: &Document, view: &View) -> Vec<Handle> {
        if !self.touch.touch_ui || doc.selections().len() != 1 {
            return Vec::new();
        }
        let s = doc.selections().primary();
        let radius = self.touch_config.handle_radius;
        let at = |kind, offset| {
            view.position_rect(doc.rope(), offset).map(|r| Handle { kind, offset, x: r.x, y: r.y + r.height, radius })
        };
        if s.is_empty() {
            at(HandleKind::Caret, s.head).into_iter().collect()
        } else {
            [at(HandleKind::Start, s.start()), at(HandleKind::End, s.end())].into_iter().flatten().collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use rustaco_view::{Metrics, Plain};

    use super::*;
    use crate::event::{InputEvent, Modifiers};
    use rustaco_core::Platform;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    struct Rig {
        c: InputController,
        d: Document,
        v: View,
        gutter: f32,
    }

    impl Rig {
        fn new(text: &str) -> Rig {
            let d = Document::new(text);
            let mut v = View::new(Metrics::new(8.0, 16.0), 400.0, 160.0);
            v.sync(d.model());
            let gutter = v.layout(d.model(), d.selections(), &Plain).gutter_width;
            Rig { c: InputController::new(Platform::Windows), d, v, gutter }
        }

        fn touch(&mut self, phase: TouchPhase, x: f32, y: f32, t: u64) -> Response {
            let ev = TouchEvent { id: 1, phase, x, y, time: ms(t) };
            self.c.handle(&mut self.d, &mut self.v, InputEvent::Touch(ev))
        }

        /// X just right of the left edge of column `col`, so it hit-tests to that column.
        fn col(&self, col: f32) -> f32 {
            self.gutter + col * 8.0 + 1.0
        }

        fn tap(&mut self, col: f32, row: f32, t: u64) {
            let (x, y) = (self.col(col), row * 16.0 + 8.0);
            self.touch(TouchPhase::Start, x, y, t);
            self.touch(TouchPhase::End, x, y, t + 40);
        }

        fn head(&self) -> usize {
            self.d.selections().primary().head
        }

        fn selected(&self) -> (usize, usize) {
            let s = self.d.selections().primary();
            (s.start(), s.end())
        }
    }

    fn long_text() -> String {
        (0..200).map(|i| format!("line number {i}\n")).collect()
    }

    #[test]
    fn a_tap_places_the_caret_and_shows_its_handle() {
        let mut r = Rig::new("hello world\nsecond");
        r.tap(3.0, 0.0, 0);
        assert_eq!(r.head(), 3);
        let handles = r.c.handles(&r.d, &r.v);
        assert_eq!(handles.len(), 1);
        assert_eq!(handles[0].kind, HandleKind::Caret);
        assert_eq!(handles[0].offset, 3);
        assert_eq!(handles[0].y, 16.0);
        assert_eq!(handles[0].x, r.gutter + 3.0 * 8.0);
    }

    #[test]
    fn taps_in_quick_succession_select_a_word_then_a_line() {
        let mut r = Rig::new("hello world\nsecond");
        r.tap(1.0, 0.0, 0);
        r.tap(1.0, 0.0, 100);
        assert_eq!(r.selected(), (0, 5));
        r.tap(1.0, 0.0, 200);
        assert_eq!(r.selected(), (0, 12));
        r.tap(1.0, 0.0, 300);
        assert!(r.d.selections().primary().is_empty());
        // Too slow for a double tap.
        r.tap(1.0, 0.0, 2000);
        assert!(r.d.selections().primary().is_empty());
    }

    #[test]
    fn dragging_scrolls_and_does_not_move_the_caret() {
        let mut r = Rig::new(&long_text());
        let r0 = r.touch(TouchPhase::Start, 100.0, 120.0, 0);
        assert!(r0.handled && r0.animating);
        // Within the slop: still a pending tap.
        r.touch(TouchPhase::Move, 100.0, 115.0, 10);
        assert_eq!(r.v.scroll_top(), 0.0);
        // Beyond it: the text follows the finger, 40 px up.
        r.touch(TouchPhase::Move, 100.0, 80.0, 50);
        assert_eq!(r.v.scroll_top(), 40.0);
        r.touch(TouchPhase::Move, 100.0, 60.0, 100);
        assert_eq!(r.v.scroll_top(), 60.0);
        // Held still before lifting: no fling.
        let end = r.touch(TouchPhase::End, 100.0, 60.0, 600);
        assert!(!end.animating);
        assert_eq!(r.head(), 0);
        assert!(r.c.handles(&r.d, &r.v).iter().all(|h| h.kind == HandleKind::Caret));
    }

    #[test]
    fn a_flick_coasts_and_slows_down() {
        let mut r = Rig::new(&long_text());
        r.touch(TouchPhase::Start, 100.0, 150.0, 0);
        // 100 px in 100 ms: 1000 px/s.
        for i in 1..=5 {
            r.touch(TouchPhase::Move, 100.0, 150.0 - 20.0 * i as f32, 20 * i);
        }
        let up = r.touch(TouchPhase::End, 100.0, 50.0, 110);
        assert!(up.animating);
        let after_drag = r.v.scroll_top();
        assert_eq!(after_drag, 100.0);
        let mut last = after_drag;
        let mut steps = Vec::new();
        let mut now = 110;
        let mut animating = true;
        while animating && now < 10_000 {
            now += 16;
            let resp = r.c.tick(&mut r.d, &mut r.v, ms(now));
            animating = resp.animating;
            steps.push(r.v.scroll_top() - last);
            last = r.v.scroll_top();
        }
        assert!(!animating, "inertia ends");
        // About speed * friction pixels, give or take the discretisation and the stop speed.
        let total = last - after_drag;
        assert!((250.0..330.0).contains(&total), "coasted {total}");
        // Each step is shorter than the one before it.
        assert!(steps.windows(2).all(|w| w[1] <= w[0] + 1e-3), "{steps:?}");
        // Time is the clock: the same flick with a coarser tick lands in the same place.
        let mut r2 = Rig::new(&long_text());
        r2.touch(TouchPhase::Start, 100.0, 150.0, 0);
        for i in 1..=5 {
            r2.touch(TouchPhase::Move, 100.0, 150.0 - 20.0 * i as f32, 20 * i);
        }
        r2.touch(TouchPhase::End, 100.0, 50.0, 110);
        let mut now = 110;
        while r2.c.tick(&mut r2.d, &mut r2.v, ms(now + 50)).animating {
            now += 50;
        }
        assert!((r2.v.scroll_top() - last).abs() < 15.0);
    }

    #[test]
    fn touching_the_text_stops_a_fling() {
        let mut r = Rig::new(&long_text());
        r.touch(TouchPhase::Start, 100.0, 150.0, 0);
        for i in 1..=5 {
            r.touch(TouchPhase::Move, 100.0, 150.0 - 20.0 * i as f32, 20 * i);
        }
        r.touch(TouchPhase::End, 100.0, 50.0, 110);
        assert!(r.c.tick(&mut r.d, &mut r.v, ms(126)).animating);
        r.touch(TouchPhase::Start, 100.0, 50.0, 130);
        let stopped = r.v.scroll_top();
        r.c.tick(&mut r.d, &mut r.v, ms(200));
        assert_eq!(r.v.scroll_top(), stopped);
    }

    #[test]
    fn a_fling_stops_at_the_end_of_the_text() {
        let mut r = Rig::new("a\nb\nc");
        r.v.scroll_by(r.d.rope(), 0.0, 0.0);
        r.touch(TouchPhase::Start, 100.0, 150.0, 0);
        for i in 1..=5 {
            r.touch(TouchPhase::Move, 100.0, 150.0 - 20.0 * i as f32, 20 * i);
        }
        r.touch(TouchPhase::End, 100.0, 50.0, 110);
        // The text is shorter than the view, so the drag already hit the end: nothing coasts.
        let end = r.v.scroll_top();
        let resp = r.c.tick(&mut r.d, &mut r.v, ms(126));
        assert!(!resp.animating);
        assert_eq!(r.v.scroll_top(), end);
    }

    #[test]
    fn a_long_press_selects_the_word_and_dragging_extends_it() {
        let mut r = Rig::new("alpha beta gamma delta");
        let (x, y) = (r.col(7.0), 8.0);
        r.touch(TouchPhase::Start, x, y, 0);
        let early = r.c.tick(&mut r.d, &mut r.v, ms(300));
        assert!(!early.long_press);
        assert!(r.d.selections().primary().is_empty());
        let fired = r.c.tick(&mut r.d, &mut r.v, ms(500));
        assert!(fired.long_press && fired.redraw);
        assert_eq!(r.selected(), (6, 10));
        // Dragging to "delta" takes the words in between.
        r.touch(TouchPhase::Move, r.col(19.0), y, 600);
        assert_eq!(r.selected(), (6, 22));
        // And back before the start extends the other way.
        r.touch(TouchPhase::Move, r.col(1.0), y, 650);
        assert_eq!(r.selected(), (0, 10));
        r.touch(TouchPhase::End, r.col(1.0), y, 700);
        // Both handles are shown.
        let kinds: Vec<_> = r.c.handles(&r.d, &r.v).iter().map(|h| h.kind).collect();
        assert_eq!(kinds, [HandleKind::Start, HandleKind::End]);
    }

    #[test]
    fn moving_cancels_a_long_press() {
        let mut r = Rig::new(&long_text());
        r.touch(TouchPhase::Start, 100.0, 100.0, 0);
        r.touch(TouchPhase::Move, 100.0, 60.0, 100);
        let resp = r.c.tick(&mut r.d, &mut r.v, ms(700));
        assert!(!resp.long_press);
        assert!(r.d.selections().primary().is_empty());
    }

    #[test]
    fn dragging_a_handle_moves_that_end_and_keeps_the_other() {
        let mut r = Rig::new("alpha beta gamma delta");
        r.d.set_selections(Selections::single(Selection::new(6, 10)));
        r.c.touch.touch_ui = true;
        let handles = r.c.handles(&r.d, &r.v);
        assert_eq!(handles.len(), 2);
        let end = handles.iter().find(|h| h.kind == HandleKind::End).unwrap();
        let (cx, cy) = end.center();
        r.touch(TouchPhase::Start, cx, cy, 0);
        // The finger sits one radius below the line it points at.
        r.touch(TouchPhase::Move, r.col(16.0), 8.0 + end.radius, 20);
        assert_eq!(r.selected(), (6, 16));
        // Dragging the end handle past the start flips the selection.
        r.touch(TouchPhase::Move, r.col(2.0), 8.0 + end.radius, 40);
        assert_eq!(r.selected(), (2, 6));
        r.touch(TouchPhase::End, 0.0, 0.0, 60);
        let start = r.c.handles(&r.d, &r.v).into_iter().find(|h| h.kind == HandleKind::Start).unwrap();
        assert_eq!(start.offset, 2);
    }

    #[test]
    fn handles_hide_after_keyboard_input_and_for_multiple_cursors() {
        let mut r = Rig::new("alpha beta");
        r.tap(2.0, 0.0, 0);
        assert!(!r.c.handles(&r.d, &r.v).is_empty());
        r.c.key_down(&mut r.d, &mut r.v, &crate::event::KeyEvent::new("arrowright", Modifiers::NONE));
        assert!(r.c.handles(&r.d, &r.v).is_empty());
        r.tap(2.0, 0.0, 1000);
        r.d.set_selections(Selections::new(vec![Selection::cursor(1), Selection::cursor(5)], 0));
        assert!(r.c.handles(&r.d, &r.v).is_empty());
    }

    #[test]
    fn a_second_finger_is_ignored() {
        let mut r = Rig::new(&long_text());
        r.touch(TouchPhase::Start, 100.0, 100.0, 0);
        let other = TouchEvent { id: 2, phase: TouchPhase::Start, x: 10.0, y: 10.0, time: ms(5) };
        assert!(!r.c.touch_event(&mut r.d, &mut r.v, other).handled);
        let other_move = TouchEvent { id: 2, phase: TouchPhase::Move, x: 10.0, y: 90.0, time: ms(10) };
        assert!(!r.c.touch_event(&mut r.d, &mut r.v, other_move).handled);
        assert_eq!(r.v.scroll_top(), 0.0);
    }
}
