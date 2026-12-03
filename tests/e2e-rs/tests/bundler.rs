//! The npm package inside a production build of Vite and of webpack 5 (bundler.spec.js).
//!
//! The builds themselves need Node and are made by `tests/e2e-bundlers/build.mjs`; run
//! `scripts/e2e-bundlers.sh`, which builds them and then runs these tests. Without the builds
//! (`RUSTACO_BUNDLED_APPS` unset) the tests are ignored. Chromium only: the build is the same
//! for every browser.
use rustaco_e2e::prelude::*;
use rustaco_e2e::site::Site;
use std::path::PathBuf;

fn dist(name: &str) -> PathBuf {
    let apps = std::env::var_os("RUSTACO_BUNDLED_APPS")
        .unwrap_or_else(|| panic!("RUSTACO_BUNDLED_APPS is not set: run scripts/e2e-bundlers.sh"));
    PathBuf::from(apps).join(name).join("dist")
}

/// Opens the built app and asserts highlighting, no failed request, no warning.
fn check(dist: PathBuf) {
    let page = Page::launch_on(BrowserKind::Chromium, Site::serve(dist));
    page.goto("/");
    // The app's top-level await finishes when both editors are ready: 30 s as before.
    page.wait_for_function("() => window.done");
    assert_eq!(page.eval("() => window.done"), json!([true, true]));
    assert_eq!(page.eval("() => window.failures"), json!([]));
    // The language modules run in the worker: its link to each model exists.
    assert_eq!(
        page.eval("() => [window.editors.a, window.editors.b].map((e) => !!e.getModel().syntax)"),
        json!([true, true])
    );

    // Pixels of the canvas: highlighted text has several text colours, plain text one.
    let colours = page.eval(
        r#"async () => {
            const out = {};
            for (const [name, e] of Object.entries(window.editors)) {
              e.schedule();
              await new Promise((r) => setTimeout(r, 1500));
              await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
              const c = e.snapshot();
              const { data } = c.getContext('2d').getImageData(0, 0, c.width, c.height);
              const seen = new Set();
              for (let i = 0; i < data.length; i += 4) {
                // Bright, saturated-enough pixels only: the background and the line band are dark.
                if (data[i] + data[i + 1] + data[i + 2] < 360) continue;
                seen.add(`${data[i] >> 5},${data[i + 1] >> 5},${data[i + 2] >> 5}`);
              }
              out[name] = seen.size;
            }
            return out;
        }"#,
    );
    assert!(colours["a"].i() > 2, "rust text has more than one colour: {colours}");
    assert!(colours["b"].i() > 2, "wgsl text has more than one colour: {colours}");

    // Chromium asks for /favicon.ico of a page that has none; Playwright's Chromium does not.
    let missing: Vec<String> = page.site().failures().into_iter().filter(|f| !f.ends_with("/favicon.ico")).collect();
    assert_eq!(missing, Vec::<String>::new());
    let noise = |m: &String| !m.contains("GL Driver Message") && !m.contains("favicon.ico");
    let mut warnings: Vec<String> = page.warnings().into_iter().filter(noise).collect();
    warnings.extend(page.errors().into_iter().filter(noise));
    assert_eq!(warnings, Vec::<String>::new());
}

#[test]
#[ignore = "needs the builds of tests/e2e-bundlers (scripts/e2e-bundlers.sh)"]
fn vite_production_build_emits_the_packs_and_the_page_highlights() {
    check(dist("vite"));
}

#[test]
#[ignore = "needs the builds of tests/e2e-bundlers (scripts/e2e-bundlers.sh)"]
fn webpack_5_build_emits_the_packs_and_the_page_highlights() {
    check(dist("webpack"));
}
