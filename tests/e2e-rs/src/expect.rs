//! Retrying checks, for things that settle a moment after the page was told to change
//! (Playwright's `expect.poll` and the auto-retrying locator assertions).

use std::fmt::Debug;
use std::thread::sleep;
use std::time::{Duration, Instant};

/// How long a check keeps retrying before the test fails.
pub const TIMEOUT: Duration = Duration::from_secs(5);

/// Calls `get` until `ok` accepts its value, and returns that value.
pub fn poll<T: Debug>(what: &str, mut get: impl FnMut() -> T, ok: impl Fn(&T) -> bool) -> T {
    let start = Instant::now();
    loop {
        let value = get();
        if ok(&value) {
            return value;
        }
        if start.elapsed() > TIMEOUT {
            panic!("{what}: still not right after {} s, last value: {value:?}", TIMEOUT.as_secs());
        }
        sleep(Duration::from_millis(50));
    }
}

/// Calls `get` until it equals `expected`.
pub fn poll_eq<T: PartialEq + Debug>(mut get: impl FnMut() -> T, expected: T) {
    poll(&format!("expected {expected:?}"), &mut get, |v| *v == expected);
}

/// Calls `get` until it differs from `unexpected`.
pub fn poll_ne<T: PartialEq + Debug>(mut get: impl FnMut() -> T, unexpected: T) {
    poll(&format!("expected anything but {unexpected:?}"), &mut get, |v| *v != unexpected);
}
