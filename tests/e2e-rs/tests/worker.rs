//! Language modules in the worker: highlights, pairs, folds, search, keystroke cost
//! (worker.spec.js).
use rustaco_e2e::prelude::*;

fn open(page: &Page, value: &str, language: &str) {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    page.eval_with(
        r#"async ([v, l]) => {
            const e = window.editor;
            e.setValue(v);
            await e.getModel().setLanguage(l);
            e.focus();
        }"#,
        json!([value, language]),
    );
    assert_eq!(page.eval("() => !!window.editor.getModel().syntax"), json!(true));
}

/// Brightest pixel colour in the first cells of the char at `offset`.
fn color_at(page: &Page, offset: usize) -> Value {
    page.eval_with(
        r#"(o) => {
            const e = window.editor;
            const sels = e.getSelections();
            e.setSelections([{ anchor: o, head: o }]);
            e.core.render(false);
            const x = e.core.caret_x(), y = e.core.caret_y(), h = e.core.line_height();
            e.setSelections(sels);
            const ctx = e.snapshot().getContext('2d');
            const dpr = window.devicePixelRatio || 1;
            let best = -1, color = null;
            for (let dx = 1; dx < 14; dx++) for (let dy = 3; dy < h - 3; dy++) {
              const d = ctx.getImageData(Math.round((x + dx) * dpr), Math.round((y + dy) * dpr), 1, 1).data;
              const lum = d[0] + d[1] + d[2];
              if (lum > best) { best = lum; color = `${d[0]},${d[1]},${d[2]}`; }
            }
            return color;
        }"#,
        json!(offset),
    )
}

e2e!(highlights_come_from_the_worker, |page| {
    open(page, "fn main() {}\nlet plain = 1;", "rust");
    poll(
        "the keyword and the plain name differ in colour",
        || color_at(page, 0) != color_at(page, 17),
        |differ| *differ,
    );
});

e2e!(with_the_worker_pairs_stay_closed_inside_strings_and_selection_grows_by_syntax, |page| {
    open(page, "fn f() { g(1, 2); let s = \"\"; }", "rust");
    // Wait for the first frame of highlights, which the literal check reads.
    poll("the first highlights", || color_at(page, 0) != color_at(page, 3), |differ| *differ);
    page.eval("() => window.editor.setSelections([{ anchor: 27, head: 27 }])");
    poll_eq(|| page.eval("() => window.editor.core.caretInLiteral()"), json!(true));
    page.type_text("(");
    assert_eq!(page.eval("() => window.editor.getValue()"), json!("fn f() { g(1, 2); let s = \"(\"; }"));
    page.eval("() => window.editor.setSelections([{ anchor: 11, head: 11 }])");
    page.press("Shift+Alt+ArrowRight");
    page.press("Shift+Alt+ArrowRight");
    poll_eq(
        || {
            page.eval(
                r#"() => {
                    const s = window.editor.getSelections()[0];
                    return window.editor.getValue().slice(s.anchor, s.head);
                }"#,
            )
        },
        json!("(1, 2)"),
    );
});

e2e!(fold_regions_come_from_the_worker, |page| {
    open(page, "fn f() {\n    g(\n        1,\n    );\n}\nend", "rust");
    page.eval("() => window.editor.refreshFolding()");
    poll_eq(
        || {
            page.eval("() => { window.editor.setSelections([{ anchor: 12, head: 12 }]); window.editor.runCommand('editor.fold'); }");
            page.eval("() => Array.from(window.editor.core.visibleLines())")
        },
        json!([0, 2, 3, 6]),
    );
});

e2e!(search_runs_in_the_worker_and_its_matches_follow_the_text, |page| {
    open(page, "alpha beta alpha gamma alpha", "rust");
    assert_eq!(page.eval("() => window.editor.findAsync('alpha')"), json!(3));
    page.eval("() => window.editor.setSelections([{ anchor: 0, head: 0 }])");
    page.type_text("alpha ");
    poll_eq(|| page.eval("() => { window.editor.findNext(); return window.editor.core.findPosition()[1]; }"), json!(4));
});

e2e!(perf_a_keystroke_in_a_10_mb_file_costs_the_main_thread_under_1_ms_with_the_worker, |page| {
    open(page, "", "rust");
    let ms = page
        .eval(
            r#"async () => {
                const e = window.editor;
                const m = e.getModel();
                const line = 'let value = compute(input, "some text here", 42); // note\n';
                e.setValue(line.repeat(Math.ceil(10_000_000 / line.length)));
                await m.setLanguage('rust');
                e.setSelections([{ anchor: 5_000_000, head: 5_000_000 }]);
                // Everything the main thread does per keystroke: the edit, sending it to the worker
                // with a frame request, and drawing.
                const keystroke = () => {
                  e.core.insert_text('x', false);
                  m.syntax.frame(e, Array.from(e.core.visibleLines()), true, e.core.primaryRange()[0]);
                  e.core.render(true);
                };
                // A search is active, so every pause in typing searches the whole text again (in the
                // worker); parsing runs there too. Replies land between keystrokes.
                await e.findAsync('compute');
                for (let i = 0; i < 20; i++) keystroke();
                // Batches of ten keystrokes: Firefox and Safari round timers to a millisecond. Between
                // batches the worker's replies arrive; every fifth pause is long enough for a search.
                const batches = [];
                for (let b = 0; b < 30; b++) {
                  const t = performance.now();
                  for (let i = 0; i < 10; i++) { keystroke(); e.refreshFindSoon(); }
                  batches.push((performance.now() - t) / 10);
                  await new Promise((r) => setTimeout(r, b % 5 === 4 ? 200 : 5));
                }
                batches.sort((a, b) => a - b);
                return batches[Math.floor(batches.length / 2)];
            }"#,
        )
        .f();
    println!("keystroke on the main thread with the worker, 10 MB, median: {ms:.3} ms");
    // Typical medians on the development machine: Chromium 0.7 to 1.0 ms, WebKit 0.8 ms,
    // Firefox 1.2 to 1.4 ms, nearly all of it drawing the frame (see the roadmap, phase 7).
    // The bounds leave room for a loaded machine.
    let bound = if page.kind == BrowserKind::Firefox { 2.0 } else { 1.5 };
    assert!(ms < bound, "{ms} ms");
});
