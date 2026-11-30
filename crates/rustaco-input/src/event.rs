//! The one event type a platform layer hands to the input controller.
//!
//! Positions are logical pixels relative to the top-left corner of the text area, the
//! coordinates of a [`rustaco_view::Frame`]. Times are monotonic durations from any fixed
//! origin of the host's choice (for example the start of the window); the controller only
//! subtracts them.

use std::time::Duration;

use rustaco_core::KeyPress;

/// Which modifier keys are held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Cmd on macOS, the Windows or Super key elsewhere.
    pub meta: bool,
}

impl Modifiers {
    pub const NONE: Modifiers = Modifiers { ctrl: false, shift: false, alt: false, meta: false };
    pub const CTRL: Modifiers = Modifiers { ctrl: true, ..Modifiers::NONE };
    pub const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };
    pub const ALT: Modifiers = Modifiers { alt: true, ..Modifiers::NONE };
    pub const META: Modifiers = Modifiers { meta: true, ..Modifiers::NONE };
}

/// A key went down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    /// The key as the keymap names it: the DOM's `key` values, lowercased, without Shift
    /// applied (`"a"`, `"["`, `"arrowleft"`, `"enter"`, `" "`, `"f5"`).
    pub key: String,
    pub modifiers: Modifiers,
    /// What the key types, if anything: none while Ctrl or Cmd is held.
    pub text: Option<String>,
}

impl KeyEvent {
    pub fn new(key: impl Into<String>, modifiers: Modifiers) -> Self {
        Self { key: key.into(), modifiers, text: None }
    }

    /// The same event with the text the key types.
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }

    /// The keymap's view of this event.
    pub fn press(&self) -> KeyPress {
        KeyPress {
            ctrl: self.modifiers.ctrl,
            shift: self.modifiers.shift,
            alt: self.modifiers.alt,
            meta: self.modifiers.meta,
            key: self.key.clone(),
        }
    }
}

impl From<KeyPress> for Modifiers {
    fn from(p: KeyPress) -> Self {
        Modifiers { ctrl: p.ctrl, shift: p.shift, alt: p.alt, meta: p.meta }
    }
}

/// Input method events: what a composing keyboard (an IME, or a soft keyboard's suggestion
/// strip) reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImeEvent {
    /// Composition text so far; empty when it was cancelled. `cursor` is the caret range
    /// inside the text in chars, when the input method gives one.
    Preedit { text: String, cursor: Option<(usize, usize)> },
    /// The input method committed `text`, replacing the composition.
    Commit(String),
    /// The input method closed without committing: the composition is dropped.
    Disabled,
}

/// Mouse buttons the controller reacts to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerKind {
    Down(Button),
    Move,
    Up(Button),
}

/// A mouse or pen event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerEvent {
    pub kind: PointerKind,
    pub x: f32,
    pub y: f32,
    pub modifiers: Modifiers,
    pub time: Duration,
}

impl PointerEvent {
    pub fn new(kind: PointerKind, x: f32, y: f32, time: Duration) -> Self {
        Self { kind, x, y, modifiers: Modifiers::NONE, time }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TouchPhase {
    Start,
    Move,
    End,
    Cancel,
}

/// One finger. Fingers other than the first one down are ignored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchEvent {
    pub id: u64,
    pub phase: TouchPhase,
    pub x: f32,
    pub y: f32,
    pub time: Duration,
}

/// A scroll wheel or trackpad step, in logical pixels: positive `dy` scrolls down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelEvent {
    pub dx: f32,
    pub dy: f32,
}

/// Everything the controller takes.
#[derive(Clone, Debug, PartialEq)]
pub enum InputEvent {
    Key(KeyEvent),
    /// Text with no key behind it (a soft keyboard that sends characters directly).
    Text(String),
    Ime(ImeEvent),
    Pointer(PointerEvent),
    Touch(TouchEvent),
    Wheel(WheelEvent),
}

/// What the host does after an event.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Response {
    /// The controller used the event.
    pub handled: bool,
    /// Something changed that needs a new frame.
    pub redraw: bool,
    /// Text for the system clipboard (a copy or cut).
    pub copy: Option<String>,
    /// The event was a paste: read the clipboard and call
    /// [`InputController::paste`](crate::InputController::paste).
    pub paste: bool,
    /// Gestures or inertia are under way: call [`InputController::tick`](crate::InputController::tick)
    /// every frame until this is false.
    pub animating: bool,
    /// A long press just selected a word: a moment for haptic feedback.
    pub long_press: bool,
}
