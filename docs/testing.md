# Testing

Three layers, from the fastest.

| Layer | Command | Needs |
| --- | --- | --- |
| Unit and integration tests of the crates | `cargo test --workspace` | Rust |
| Browser tests of the web editor, Chromium and Firefox | `./scripts/e2e.sh` | Rust, `web/pkg`, two browsers |
| Bundler check: Vite 7 and webpack 5 build the npm package | `./scripts/e2e-bundlers.sh` | Rust, **Node**, `web/pkg`, Chromium |

`./scripts/ci.sh` runs the first layer with the format, lint, size and licence checks; `./scripts/ci.sh --e2e` adds the browser tests.

## Browser tests

The tests are the Rust crate `tests/e2e-rs`. It is not a member of the main workspace (like `fuzz/`), so `cargo test --workspace` does not start browsers and the crate keeps its own `Cargo.lock`.

```
./scripts/build-web.sh          # once, and after changing the editor: builds web/pkg
./scripts/e2e.sh                # everything: tests in parallel, then the perf_ tests one at a time
./scripts/e2e.sh editing::drag  # tests whose name contains the filter
./scripts/e2e.sh firefox        # one browser
```

`scripts/e2e-browsers.sh` downloads Chrome for Testing and Firefox (Linux x86-64) into `target/e2e-browsers/` when they are missing; it needs `curl`, `unzip`, `tar` and `xz`. Other browsers can be named with `RUSTACO_CHROMIUM` and `RUSTACO_FIREFOX` (paths of the executables); without either, the tests look on the `PATH`. `E2E_THREADS` sets how many tests run at once (default 4). `RUSTACO_E2E_NO_SANDBOX=1` adds `--no-sandbox` to Chromium, which a container running as root needs.

### How it works

- Every test starts its own headless browser with a fresh profile, opens one page in a 1280 by 720 viewport, and closes the browser at the end, also when the test fails. A test does not see another test's cookies, storage or focus.
- Chromium is driven over the DevTools protocol and Firefox over WebDriver BiDi, each on the WebSocket the browser opens itself. There is no driver executable and no Node. `src/ws.rs` is the connection, `src/browser.rs` starts the browsers, `src/driver.rs` holds the few calls that differ (navigate, evaluate, keys, mouse), and `src/page.rs` has the calls the tests use (`eval`, `press`, `type_text`, `mouse_*`, `locator`).
- Every test has its own static file server for `web/` on a free port (`src/site.rs`). A test can make it answer a path with 404 (`page.site().fail("/syntax-python/")`) or hold the answer back (`page.site().delay(...)`).
- The language server of the LSP test is `src/lsp.rs`, a WebSocket server per test (`page.lsp_url()`).
- A script that has to run in the page stays JavaScript, in a Rust raw string passed to `page.eval`. The result comes back as JSON.
- `page.locator("css")` finds elements in the page and inside open shadow roots. Its `expect_*` methods retry for 5 seconds, like `poll_eq` and `poll` for values that settle after a moment.

### Writing a test

```rust
use rustaco_e2e::prelude::*;

e2e!(typing_inserts_text, |page| {
    page.goto("/");
    page.wait_for_function("() => window.editor");
    page.eval("() => window.editor.focus()");
    page.type_text("hello");
    assert_eq!(page.eval("() => window.editor.getValue()"), json!("hello"));
});
```

`e2e!` makes two tests, `typing_inserts_text::chromium` and `typing_inserts_text::firefox`. `e2e!(name, skip firefox "reason", |page| { ... })` leaves a test out in Firefox and lists it as ignored with the reason. Tests that measure time start their name with `perf_`; `scripts/e2e.sh` runs them alone.

### What the files cover

One file per area, in `tests/e2e-rs/tests/`: `editing` (typing, keymap, mouse, find, folding, decorations, IME, scrolling), `features` (hover, hints, definition, rename, code lenses, semantic tokens, inlay hints), `markers`, `readonly`, `providers`, `services` (language modules as services in the worker), `syntax`, `worker`, `diff`, `split`, `dispose`, `embedding` (strict CSP, Shadow DOM), `pack_failure`, `lsp`.

### Differences from the Playwright suite it replaced

- WebKit is not covered. Playwright's WebKit build could not run on the Linux test machine, and the Rust crates for browser automation drive Chromium (DevTools protocol) or any browser with a WebDriver server; no route to WebKit that gives the events and input the tests need was found or built.
- Pointer positions are CSS pixels as numbers. Chromium truncates them to whole pixels in `clientX` and Firefox rounds them, so a click at the exact middle of a cell can land on either side. The font test clicks at 5.4 cells instead of 5.5 for that reason.
- The test of 50 created and disposed editors compares listeners, observers and intervals exactly and allows the page's own editor to have one animation frame pending when the count is taken.
- `page.route` is replaced by the per-test server (404 and delay rules).
- Firefox in headless mode here has no WebGL2, so its text layer falls back to the canvas, as it did under Playwright.

## Bundler check

The only part of the suite that needs Node, because it tests npm bundlers. `./scripts/e2e-bundlers.sh`:

1. `tests/e2e-bundlers/build.mjs` (own `package.json`; `npm ci` installs Vite 7 and webpack 5) unpacks the tarball that `./scripts/pack-web.sh` writes with `npm pack`, builds a small app with each bundler into `target/e2e-bundled/`, and checks that each build contains the language modules and at least three `.wasm` files.
2. `tests/e2e-rs/tests/bundler.rs` serves each build and opens it in Chromium: both editors are ready, no pack failed to load, the canvas has several text colours, no request got a 4xx and the console has no warning or error. These two tests are `#[ignore]` and run only through the script.
