//! Browser tests of the Rustaco web editor, in Rust.
//!
//! Each test opens a fresh headless browser and a page served by its own static server, then
//! drives the editor through its public API, the keyboard and the mouse. Chromium is driven
//! over the DevTools protocol and Firefox over WebDriver BiDi (`browser.rs`, `driver.rs`); the
//! calls the tests make on a page are in `page.rs`.
//!
//! A test is written once with `e2e!` and runs in both browsers:
//!
//! ```ignore
//! e2e!(typing_inserts_text, |page| {
//!     page.goto("/");
//!     page.wait_for_function("() => window.editor");
//!     page.press("a");
//! });
//! ```

pub mod browser;
pub mod driver;
pub mod expect;
pub mod keys;
pub mod lsp;
pub mod page;
pub mod site;
mod ws;

pub use browser::BrowserKind;
pub use page::Page;

pub mod prelude {
    pub use crate::browser::BrowserKind;
    pub use crate::e2e;
    pub use crate::expect::{poll, poll_eq, poll_ne};
    pub use crate::page::{Click, MAC, MOD, Page, Rect};
    pub use crate::{ValueExt, run};
    pub use serde_json::{Value, json};
}

/// Runs one test body in a fresh browser of `kind`.
pub fn run(kind: BrowserKind, body: fn(&Page)) {
    let page = Page::launch(kind);
    body(&page);
}

/// Reading page results in the type a test expects, with a message that shows the value.
pub trait ValueExt {
    fn i(&self) -> i64;
    fn f(&self) -> f64;
    fn s(&self) -> &str;
    fn b(&self) -> bool;
    /// True when the value is absent or null, which is what `undefined` becomes.
    fn missing(&self) -> bool;
}

impl ValueExt for serde_json::Value {
    fn i(&self) -> i64 {
        self.as_i64().unwrap_or_else(|| panic!("not an integer: {self}"))
    }
    fn f(&self) -> f64 {
        self.as_f64().unwrap_or_else(|| panic!("not a number: {self}"))
    }
    fn s(&self) -> &str {
        self.as_str().unwrap_or_else(|| panic!("not a string: {self}"))
    }
    fn b(&self) -> bool {
        self.as_bool().unwrap_or_else(|| panic!("not a boolean: {self}"))
    }
    fn missing(&self) -> bool {
        self.is_null()
    }
}

/// Defines a test that runs in Chromium and in Firefox, as `name::chromium` and `name::firefox`.
///
/// `e2e!(name, skip firefox "reason", |page| { ... })` leaves the test out in Firefox: it is
/// listed as ignored with the reason.
#[macro_export]
macro_rules! e2e {
    ($name:ident, |$page:ident| $body:block) => {
        mod $name {
            #[allow(unused_imports)]
            use super::*;
            fn body($page: &$crate::Page) $body
            #[test]
            fn chromium() {
                $crate::run($crate::BrowserKind::Chromium, body);
            }
            #[test]
            fn firefox() {
                $crate::run($crate::BrowserKind::Firefox, body);
            }
        }
    };
    ($name:ident, skip firefox $reason:literal, |$page:ident| $body:block) => {
        mod $name {
            #[allow(unused_imports)]
            use super::*;
            fn body($page: &$crate::Page) $body
            #[test]
            fn chromium() {
                $crate::run($crate::BrowserKind::Chromium, body);
            }
            #[test]
            #[ignore = $reason]
            fn firefox() {
                $crate::run($crate::BrowserKind::Firefox, body);
            }
        }
    };
}
