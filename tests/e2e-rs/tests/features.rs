//! Editor features driven by a toy language's providers: hover, parameter hints, definition,
//! rename, format, quick fix, outline, code lenses, semantic tokens, inlay hints
//! (features.spec.js).
use rustaco_e2e::prelude::*;
use std::time::{SystemTime, UNIX_EPOCH};

const PROGRAM: &str =
    "fn add(a, b) {\n    let sum = a + b;\n    print(sum);\n}\nlet total = add(1, 2);\nvar old = 1;\n";

fn open(page: &Page, value: &str) {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    page.eval_with(
        r#"async (v) => {
            const { registerDemoLanguage } = await import('/demo-language.js');
            window.demo ??= registerDemoLanguage();
            const e = window.editor;
            e.setValue(v);
            await e.getModel().setLanguage('demo');
            e.focus();
            // Code lenses open space above lines; let them land before measuring positions.
            await e.features.refreshCodeLens();
        }"#,
        json!(value),
    );
}

fn value(page: &Page) -> Value {
    page.eval("() => window.editor.getValue()")
}

fn set_cursor(page: &Page, offset: usize) {
    page.eval_with("(o) => window.editor.setSelections([{ anchor: o, head: o }])", json!(offset));
}

/// Viewport-relative point inside the char at `offset`, in canvas coordinates.
fn point(page: &Page, offset: usize) -> (f64, f64) {
    let p = page.eval_with(
        r#"(o) => {
            const e = window.editor;
            const p = e.core.positionOf(o);
            return { x: p[0] + 3, y: p[1] + p[2] / 2 };
        }"#,
        json!(offset),
    );
    (p["x"].f(), p["y"].f())
}

const FIRST_SELECTION: &str = "() => window.editor.getSelections()[0]";

e2e!(hover_shows_the_declaration, |page| {
    open(page, PROGRAM);
    let at = PROGRAM.find("add(1").unwrap();
    page.eval("() => window.editor.core.render(false)");
    let (x, y) = point(page, at + 1);
    let canvas = page.locator("canvas").first().bounding_box();
    page.mouse_move(canvas.x + x, canvas.y + y);
    let hover = page.locator(r#"[role="tooltip"][aria-label="Hover"]"#);
    hover.expect_contains("fn add(a, b)");
    hover.expect_contains("Declared on line 1.");
});

e2e!(parameter_hints_follow_the_argument, |page| {
    open(page, PROGRAM);
    set_cursor(page, PROGRAM.len());
    page.type_text("add(");
    let hints = page.locator(r#"[role="tooltip"][aria-label="Parameter hints"]"#);
    hints.expect_contains("add(a, b)");
    hints.locator("b").expect_text("a");
    page.type_text("1, ");
    hints.locator("b").expect_text("b");
    page.press("Escape");
    hints.expect_hidden();
});

e2e!(go_to_definition_with_f12_and_ctrl_click_references_in_a_peek_view, |page| {
    open(page, PROGRAM);
    let usage = PROGRAM.find("add(1").unwrap();
    set_cursor(page, usage + 1);
    page.press("F12");
    poll_eq(|| page.eval(FIRST_SELECTION), json!({ "anchor": 3, "head": 6 }));

    let sum_use = PROGRAM.find("print(sum").unwrap() + 6;
    let (x, y) = point(page, sum_use + 1);
    let canvas = page.locator("canvas").first().bounding_box();
    page.key_down(MOD);
    page.mouse_click(canvas.x + x, canvas.y + y);
    page.key_up(MOD);
    let sum_decl = PROGRAM.find("sum").unwrap();
    poll_eq(|| page.eval(FIRST_SELECTION), json!({ "anchor": sum_decl, "head": sum_decl + 3 }));

    page.press("Shift+F12");
    let peek = page.locator(r#"[role="listbox"][aria-label="References"]"#);
    peek.expect_contains("2 references");
    peek.locator(r#"[role="option"]"#).nth(1).dispatch_event("mousedown");
    peek.expect_hidden();
    assert_eq!(page.eval(FIRST_SELECTION)["anchor"], json!(sum_use));
});

e2e!(rename_format_and_a_quick_fix_edit_the_text_as_one_step_each, |page| {
    open(page, "let  x  =  1;\t\nprint(x);\nvar y = x;\n");
    set_cursor(page, 6);
    page.press("F2");
    let input = page.locator(r#"input[aria-label="Rename"]"#);
    input.expect_value("x");
    input.fill("count");
    input.press("Enter");
    poll_eq(|| value(page), json!("let  count  =  1;\t\nprint(count);\nvar y = count;\n"));
    page.press("Shift+Alt+F");
    poll_eq(|| value(page), json!("let  count = 1;\nprint(count);\nvar y = count;\n"));
    page.press(&format!("{MOD}+z"));
    assert_eq!(value(page), json!("let  count  =  1;\t\nprint(count);\nvar y = count;\n"));

    let at = value(page).s().find("var").unwrap() + 1;
    set_cursor(page, at);
    page.press(&format!("{MOD}+."));
    let menu = page.locator(r#"[role="dialog"][aria-label="Code actions"]"#);
    menu.expect_contains("Change var to let");
    page.press("Enter");
    poll("the quick fix applied", || value(page), |v| v.as_str().is_some_and(|s| s.contains("let y = count;")));
});

e2e!(document_highlights_folding_ranges_and_quick_outline_come_from_providers, |page| {
    open(page, PROGRAM);
    set_cursor(page, PROGRAM.find("sum").unwrap() + 1);
    // The provider marks both uses of `sum`; the built-in word highlight is off meanwhile.
    poll_eq(|| page.eval("() => window.editor.occurrencesFromProvider"), json!(true));

    page.eval("() => window.editor.refreshFolding()");
    poll_eq(
        || {
            page.eval("() => { window.editor.setSelections([{ anchor: 2, head: 2 }]); window.editor.runCommand('editor.fold'); }");
            page.eval("() => Array.from(window.editor.core.visibleLines())")
        },
        json!([0, 1, 3, 7]),
    );
    page.eval("() => window.editor.runCommand('editor.unfoldAll')");

    page.press(&format!("{MOD}+Shift+o"));
    let outline = page.locator(r#"[role="dialog"][aria-label="Go to symbol"]"#);
    outline.locator(r#"[role="option"]"#).expect_count(3);
    page.type_text("total");
    page.press("Enter");
    assert_eq!(page.eval(FIRST_SELECTION)["head"], json!(PROGRAM.find("total").unwrap()));
});

e2e!(code_lenses_sit_above_their_lines_and_run_their_command, |page| {
    open(page, PROGRAM);
    page.eval("() => window.editor.features.refreshCodeLens()");
    let lens = page.locator(r#"[role="group"][aria-label="Code lens"]"#);
    lens.expect_text("1 reference");
    lens.locator("span").dispatch_event("mousedown");
    assert_eq!(page.eval(FIRST_SELECTION), json!({ "anchor": 3, "head": 6 }));
});

e2e!(without_a_symbol_provider_the_outline_comes_from_the_syntax_tree, |page| {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    let names = page.eval(
        r#"async () => {
            const e = window.editor;
            e.setValue('struct P;\nimpl P {\n    fn a() {}\n    fn b() {}\n}\nfn main() {}\n');
            await e.getModel().setLanguage('rust');
            const symbols = await e.getDocumentSymbols();
            const walk = (list) => list.flatMap((s) => [s.name, ...walk(s.children)]);
            return walk(symbols);
        }"#,
    );
    assert_eq!(names, json!(["P", "P", "a", "b", "main"]));
});

/// The brightest pixel colour around the char at `offset`, as "r,g,b".
fn color_at(page: &Page, offset: usize) -> Value {
    page.eval_with(
        r#"(o) => {
            const e = window.editor;
            e.core.render(false);
            const p = e.core.positionOf(o);
            const ctx = e.snapshot().getContext('2d');
            const dpr = window.devicePixelRatio || 1;
            let best = -1, color = null;
            for (let dx = 1; dx < 14; dx++) for (let dy = 3; dy < p[2] - 3; dy++) {
              const d = ctx.getImageData(Math.round((p[0] + dx) * dpr), Math.round((p[1] + dy) * dpr), 1, 1).data;
              if (d[0] + d[1] + d[2] > best) { best = d[0] + d[1] + d[2]; color = `${d[0]},${d[1]},${d[2]}`; }
            }
            return color;
        }"#,
        json!(offset),
    )
}

e2e!(semantic_tokens_colour_a_language_without_a_grammar_inlay_hints_push_text_right, |page| {
    open(page, PROGRAM);
    let plain = color_at(page, PROGRAM.find("old").unwrap());
    page.eval("() => window.editor.features.refreshSemanticTokens((name) => window.rustacoStyleId(name))");
    poll_ne(|| color_at(page, 0), plain);

    page.eval("() => window.editor.setValue('let n = 5;')");
    let eq = "let n ".len();
    let x_of = || {
        page.eval_with(
            "(o) => { window.editor.core.render(false); return window.editor.core.positionOf(o)[0]; }",
            json!(eq),
        )
        .f()
    };
    let before = x_of();
    page.eval("() => window.editor.features.refreshInlayHints()");
    poll("inlay hints push the text right", x_of, |x| *x > before);
});

e2e!(provider_text_never_becomes_html_oversized_pastes_are_refused, |page| {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    page.eval(
        r#"async () => {
            const { languages } = await import('/rustaco.js');
            languages.registerHoverProvider('html-probe', {
              provideHover: () => ({ contents: ['<img src=x onerror="window.injected=1"> **bold** <b>tag</b>'] }),
            });
            const e = window.editor;
            e.setValue('word');
            await e.getModel().setLanguage('html-probe');
            e.focus();
            e.setSelections([{ anchor: 1, head: 1 }]);
            e.runCommand('editor.action.showHover');
        }"#,
    );
    let hover = page.locator(r#"[role="tooltip"][aria-label="Hover"]"#);
    hover.expect_contains("<img src=x");
    assert_eq!(hover.locator("img").count(), 0);
    assert!(page.eval("() => window.injected").missing());

    let refused = page.eval(
        r#"() => {
            const e = window.editor;
            e.setOptions({ maxPasteLength: 10 });
            let seen = 0;
            e.onDidRefusePaste((n) => { seen = n; });
            const input = document.querySelector('textarea');
            const data = new DataTransfer();
            data.setData('text/plain', 'x'.repeat(11));
            input.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
            return { seen, value: e.getValue() };
        }"#,
    );
    // Firefox ignores data in synthetic clipboard events; there nothing is pasted either way.
    if refused["seen"].i() != 0 {
        assert_eq!(refused["seen"], json!(11));
    }
    assert_eq!(refused["value"], json!("word"));
});

e2e!(a_hover_opened_from_the_keyboard_stays_when_the_pointer_rests_at_the_editor_top_left, |page| {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    let canvas = page.locator("canvas").first().bounding_box();
    page.mouse_move(canvas.x + 1.0, canvas.y + 1.0);
    page.eval(
        r#"async () => {
            const { languages } = await import('/rustaco.js');
            languages.registerHoverProvider('corner-probe', {
              provideHover: async () => ({ contents: ['corner answer'] }),
            });
            const e = window.editor;
            e.setValue('word');
            await e.getModel().setLanguage('corner-probe');
            e.focus();
            e.setSelections([{ anchor: 1, head: 1 }]);
            e.runCommand('editor.action.showHover');
        }"#,
    );
    let hover = page.locator(r#"[role="tooltip"][aria-label="Hover"]"#);
    hover.expect_visible();
    // Past the 200 ms hide timer: poll for the card to be gone; it must not go.
    let t0 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    page.wait_for_function_with("(t) => Date.now() - t > 400", json!(t0));
    hover.expect_visible();
    hover.expect_contains("corner answer");
});

e2e!(a_newer_request_cancels_the_token_of_the_one_before_its_late_answer_is_dropped, |page| {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    let result = page.eval(
        r#"async () => {
            const { languages } = await import('/rustaco.js');
            const tokens = [];
            languages.registerHoverProvider('slow-probe', {
              provideHover: async (model, offset, token) => {
                tokens.push(token);
                const n = tokens.length;
                await new Promise((r) => setTimeout(r, n === 1 ? 300 : 10));
                return { contents: [`answer ${n}`] };
              },
            });
            const e = window.editor;
            e.setValue('word');
            await e.getModel().setLanguage('slow-probe');
            e.focus();
            e.setSelections([{ anchor: 1, head: 1 }]);
            e.runCommand('editor.action.showHover');
            await new Promise((r) => setTimeout(r, 50));
            e.runCommand('editor.action.showHover');
            await new Promise((r) => setTimeout(r, 500));
            return { first: tokens[0].isCancellationRequested, second: tokens[1].isCancellationRequested };
        }"#,
    );
    assert_eq!(result, json!({ "first": true, "second": false }));
    let hover = page.locator(r#"[role="tooltip"][aria-label="Hover"]"#);
    hover.expect_contains("answer 2");
    hover.expect_not_contains("answer 1");
});
