//! Language modules on the main thread: colours, edits, themes, brackets, folds (syntax.spec.js).
use rustaco_e2e::prelude::*;

fn open(page: &Page, value: &str, language: &str) {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    page.eval_with(
        r#"async ([v, l]) => {
            const e = window.editor;
            e.setValue(v);
            // These tests talk to the language module directly, so it runs on the main thread;
            // worker.spec.js covers the worker.
            e.getModel().useWorker = false;
            await e.getModel().setLanguage(l);
            e.focus();
        }"#,
        json!([value, language]),
    );
}

/// Most common non-background colour around the char at `offset`, as "r,g,b" (null if none).
fn color_at(page: &Page, offset: usize) -> Value {
    page.eval_with(
        r#"(o) => {
            const e = window.editor;
            const sels = e.getSelections();
            e.setSelections([{ anchor: 0, head: 0 }]);
            e.getModel().updateHighlighter(1e9);
            const [first, end] = e.core.visibleLines();
            e.core.setHighlights(first, end, e.getModel().highlighter.highlight(first, end, false));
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
              if (lum < 200) continue; // background and current-line band
              // The most covered pixel is the brightest; edges are blended with the background.
              if (lum > best) { best = lum; color = `${d[0]},${d[1]},${d[2]}`; }
            }
            return color;
        }"#,
        json!(offset),
    )
}

const LOADED_PACKS: &str =
    "() => performance.getEntriesByType('resource').map((r) => r.name).filter((n) => n.includes('/syntax-'))";

fn loaded_has(page: &Page, part: &str) -> bool {
    page.eval(LOADED_PACKS).as_array().unwrap().iter().any(|n| n.s().contains(part))
}

e2e!(language_modules_load_on_demand_and_colour_tokens, |page| {
    open(page, "fn main() {}\n// note", "rust");
    let keyword = color_at(page, 0);
    let comment = color_at(page, 14);
    assert!(!keyword.is_null());
    assert!(!comment.is_null());
    assert_ne!(keyword, comment);
    assert!(loaded_has(page, "syntax-rust/"));
    assert!(!loaded_has(page, "syntax-python/"));
});

e2e!(highlights_follow_typing, |page| {
    open(page, "x", "rust");
    let plain = color_at(page, 0);
    page.eval("() => window.editor.setSelections([{ anchor: 0, head: 0 }])");
    page.type_text("let ");
    assert_ne!(color_at(page, 0), plain);
});

e2e!(the_language_module_keeps_the_same_text_through_every_kind_of_edit, |page| {
    open(page, "fn a() {\r\n    1\r\n}\r\n", "rust");
    page.eval("() => window.editor.setSelections([{ anchor: 3, head: 3 }, { anchor: 14, head: 14 }])");
    page.type_text("é😀 ");
    page.press("Enter");
    page.press("Backspace");
    page.press(&format!("{MOD}+z"));
    page.press(&format!("{MOD}+Shift+z"));
    page.eval(
        r#"() => {
            const dt = new DataTransfer();
            dt.setData('text/plain', 'x\r\ny');
            window.editor.input.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
        }"#,
    );
    page.press(&format!("{MOD}+a"));
    page.press("Delete");
    page.type_text("struct S;");
    let pair = page.eval(
        r#"() => {
            const m = window.editor.getModel();
            m.syncHighlighter();
            return [m.getValue(), m.highlighter.text()];
        }"#,
    );
    assert_eq!(pair[1], pair[0]);
});

e2e!(set_value_resets_the_language_module_unknown_languages_are_refused, |page| {
    open(page, "a", "json");
    page.eval("() => window.editor.setValue('{\"k\": 1}')");
    let text =
        page.eval("() => { const m = window.editor.getModel(); m.syncHighlighter(); return m.highlighter.text(); }");
    assert_eq!(text, json!("{\"k\": 1}"));
    assert_eq!(page.eval("() => window.editor.getModel().setLanguage('klingon')"), json!(false));
    assert_eq!(page.eval("() => window.editor.getModel().setLanguage('')"), json!(true));
});

e2e!(perf_highlighting_keeps_a_keystroke_fast_in_a_100k_line_file, |page| {
    open(page, "", "rust");
    let ms = page
        .eval(
            r#"async () => {
                const e = window.editor;
                const m = e.getModel();
                e.setValue(Array.from({ length: 100_000 }, (_, i) => `let v${i} = compute(${i}, "text"); // c`).join('\n'));
                await m.setLanguage('rust');
                e.setSelections([{ anchor: 1_500_000, head: 1_500_000 }]);
                const frame = () => {
                  m.updateHighlighter(4);
                  const [a, b] = e.core.visibleLines();
                  e.core.setHighlights(a, b, m.highlighter.highlight(a, b, true));
                  e.core.render(true);
                };
                m.updateHighlighter(1e9);
                frame();
                // The best of three rounds: the browsers of the other projects run at the same time.
                let best = Infinity;
                for (let round = 0; round < 3; round++) {
                  const t = performance.now();
                  for (let i = 0; i < 50; i++) { e.core.insert_text('x'); frame(); }
                  best = Math.min(best, (performance.now() - t) / 50);
                }
                return best;
            }"#,
        )
        .f();
    println!("keystroke with highlighting: {ms:.2} ms");
    // Parsing gets 4 ms per frame; the rest is edit transfer, highlighting and drawing. One
    // frame at 60 Hz is the bound until parsing moves to a worker (roadmap phase 7).
    assert!(ms < 16.0, "{ms} ms");
});

e2e!(a_long_parse_finishes_over_several_frames_and_then_colours_the_text, |page| {
    open(page, "", "");
    let result = page.eval(
        r#"async () => {
            const e = window.editor;
            const m = e.getModel();
            e.setValue(Array.from({ length: 50_000 }, (_, i) => `fn f${i}() -> u32 { ${i} }`).join('\n'));
            await m.setLanguage('rust');
            let frames = 0;
            while (!m.updateHighlighter(4)) frames++;
            const quads = m.highlighter.highlight(0, 5, false);
            return { frames, colouredSpans: quads.length / 4 };
        }"#,
    );
    assert!(result["frames"].i() > 1, "{result}");
    assert!(result["colouredSpans"].f() > 5.0, "{result}");
});

e2e!(scripts_inside_html_are_coloured_as_java_script, |page| {
    open(page, "<script>\nconst x = 1;\n</script>", "html");
    let plain_text = json!("212,212,212");
    let keyword = color_at(page, 9);
    assert!(!keyword.is_null());
    assert_ne!(keyword, plain_text);
});

e2e!(sql_kotlin_and_dockerfile_are_coloured_by_the_text_mate_module, |page| {
    let plain_text = json!("212,212,212");
    open(page, "SELECT name FROM users; -- c", "sql");
    assert_ne!(color_at(page, 0), plain_text);
    assert!(loaded_has(page, "syntax-textmate/"));

    for (lang, text) in [("kotlin", "fun main() {}"), ("dockerfile", "FROM rust:1")] {
        let ok = page.eval_with(
            "([l, t]) => { window.editor.setValue(t); return window.editor.getModel().setLanguage(l); }",
            json!([lang, text]),
        );
        assert_eq!(ok, json!(true));
        assert_ne!(color_at(page, 0), plain_text, "{lang}");
    }
});

e2e!(themes_change_the_editor_surface_and_token_colours, |page| {
    open(page, "fn main() {}", "rust");
    let background = || {
        page.eval(
            r#"() => {
                const e = window.editor;
                e.core.render(false);
                const d = e.snapshot().getContext('2d').getImageData(e.canvas.width - 40, e.canvas.height - 40, 1, 1).data;
                return `${d[0]},${d[1]},${d[2]}`;
            }"#,
        )
    };
    assert_eq!(background(), json!("30,30,30"));
    page.eval("() => window.rustacoSetTheme('light')");
    assert_eq!(background(), json!("255,255,255"));
    page.eval("() => window.rustacoSetTheme('high-contrast')");
    assert_eq!(background(), json!("0,0,0"));
    page.eval(
        r##"() => window.rustacoSetTheme({
            type: 'dark',
            colors: { 'editor.background': '#102030' },
            tokenColors: [{ scope: 'keyword', settings: { foreground: '#ff0000' } }],
        })"##,
    );
    assert_eq!(background(), json!("16,32,48"));
    // Glyph coverage from the WebGL atlas tops out a step below full, so allow one or two.
    let colour = color_at(page, 0);
    let rgb: Vec<i64> = colour.s().split(',').map(|n| n.parse().unwrap()).collect();
    assert!(rgb[0] >= 252, "{colour}");
    assert!(rgb[1] + rgb[2] <= 4, "{colour}");
    page.eval("() => window.rustacoSetTheme('dark')");
});

e2e!(expand_selection_follows_the_syntax_tree_no_auto_closing_inside_strings, |page| {
    open(page, "fn f() { g(1, 2); let s = \"\"; }", "rust");
    page.eval("() => { window.editor.getModel().updateHighlighter(1e9); window.editor.setSelections([{ anchor: 11, head: 11 }]); }");
    page.press("Shift+Alt+ArrowRight");
    let first = page.eval("() => window.editor.getSelections()[0]");
    assert_eq!(first, json!({ "anchor": 11, "head": 12 }));
    let selected = || {
        page.eval("() => { const s = window.editor.getSelections()[0]; return window.editor.getValue().slice(s.anchor, s.head); }")
    };
    page.press("Shift+Alt+ArrowRight");
    assert_eq!(selected(), json!("(1, 2)"));
    page.press("Shift+Alt+ArrowRight");
    assert_eq!(selected(), json!("g(1, 2)"));
    page.press("Shift+Alt+ArrowLeft");
    page.press("Shift+Alt+ArrowLeft");
    assert_eq!(page.eval("() => window.editor.getSelections()[0]"), json!({ "anchor": 11, "head": 12 }));

    page.eval("() => window.editor.setSelections([{ anchor: 27, head: 27 }])");
    page.type_text("(");
    assert!(page.eval("() => window.editor.getValue()").s().contains("let s = \"(\";"));
});

e2e!(matching_brackets_jump_with_the_tree_and_by_text_depth_colours, |page| {
    let jump = format!("{MOD}+Shift+Backslash");
    open(page, "fn f() { g(h(1), \")\"); }", "rust");
    page.eval("() => { const e = window.editor; e.getModel().updateHighlighter(1e9); e.setSelections([{ anchor: 10, head: 10 }]); e.core.render(true); }");
    page.eval("() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))");
    page.press(&jump);
    assert_eq!(page.eval("() => window.editor.getSelections()[0].head"), json!(20));
    let styles = page.eval(
        r#"() => {
            const q = window.editor.getModel().highlighter.highlight(0, 1, true);
            const at = (col) => { for (let i = q.length - 4; i >= 0; i -= 4) if (q[i + 1] === col) return q[i + 3]; return -1; };
            return { outer: at(7), mid: at(10), inner: at(12) };
        }"#,
    );
    assert_ne!(styles["outer"], styles["mid"]);
    assert_ne!(styles["mid"], styles["inner"]);

    page.eval("async () => { const e = window.editor; e.setValue('(a [b] c)'); await e.getModel().setLanguage(''); e.setSelections([{ anchor: 0, head: 0 }]); }");
    page.eval("() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))");
    page.press(&jump);
    assert_eq!(page.eval("() => window.editor.getSelections()[0].head"), json!(8));
});

e2e!(rulers_and_indentation_guides_are_drawn, |page| {
    open(page, "fn f() {\n    x\n}", "rust");
    let pixel = page.eval(
        r#"() => {
            const e = window.editor;
            e.setOptions({ rulers: [20] });
            e.core.render(false);
            const dpr = window.devicePixelRatio || 1;
            const gutter = e.core.caret_x(); // caret at offset 0 sits at the start of the text area
            const cw = (() => { e.setSelections([{ anchor: 1, head: 1 }]); e.core.render(false); return e.core.caret_x() - gutter; })();
            const x = Math.floor((gutter + 20 * cw) * dpr);
            const d = e.snapshot().getContext('2d').getImageData(x, Math.round(200 * dpr), 1, 1).data;
            return `${d[0]},${d[1]},${d[2]}`;
        }"#,
    );
    assert_eq!(pixel, json!("90,90,90"));
});

e2e!(fold_regions_come_from_the_syntax_tree, |page| {
    open(page, "fn f() {\n    g(\n        1,\n    );\n}\nend", "rust");
    page.eval("() => window.editor.refreshFolding()");
    page.eval(
        "() => { window.editor.setSelections([{ anchor: 12, head: 12 }]); window.editor.runCommand('editor.fold'); }",
    );
    // The cursor is on line 1, which heads the call's arguments; only line 2 is hidden.
    assert_eq!(page.eval("() => Array.from(window.editor.core.visibleLines())"), json!([0, 2, 3, 6]));
});
