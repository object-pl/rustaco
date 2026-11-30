//! Input handling for Rustaco text areas, without a windowing system.
//!
//! A platform layer converts its events (winit, the DOM, Android's `GameActivity`) into
//! [`InputEvent`] and gives them to an [`InputController`] together with the
//! [`Document`](rustaco_core::Document) and the [`View`](rustaco_view::View) of the focused
//! text area. The controller edits the document, moves the cursors and scrolls the view, and
//! answers with a [`Response`]: whether to redraw, text for the clipboard, whether it needs a
//! paste, whether an animation is running.
//!
//! What is here:
//!
//! - keys through a [`Keymap`](rustaco_core::Keymap) with the editor's `when` context, page and
//!   vertical moves through `View::vertical_target` so they step over folds and wrapped rows,
//!   typing with auto-closing pairs;
//! - IME preedit and commit, and the surrounding-text model in [`ime`] for platforms whose
//!   input method keeps its own copy of the text;
//! - mouse: click counting (word, line), drag selection, Shift to extend, Alt for more cursors;
//! - wheel scrolling;
//! - touch ([`touch`]): tap, drag to scroll with inertia, long press to select a word,
//!   double and triple tap, selection handles as data;
//! - the caret kept in view after every edit;
//! - accessibility data about the caret in [`access`].
//!
//! Time comes in with the events and with [`InputController::tick`], so everything is
//! deterministic and testable.

pub mod access;
mod controller;
mod event;
pub mod ime;
pub mod touch;

pub use access::{
    AccessDiagnostic, AccessLine, AccessOptions, AccessPosition, AccessSelection, AccessSnapshot, Severity,
};
pub use controller::{InputController, host_platform};
pub use event::{
    Button, ImeEvent, InputEvent, KeyEvent, Modifiers, PointerEvent, PointerKind, Response, TouchEvent, TouchPhase,
    WheelEvent,
};
pub use ime::{Applied, ImeState, ImeWindow};
pub use touch::{Handle, HandleKind, TouchConfig};
