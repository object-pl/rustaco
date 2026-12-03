//! The language modules run as language servers in the worker (`rustaco-worker.js`), and the
//! editor reaches them through LSP: highlighting through `rustaco/highlight`, the rest
//! through the standard requests (services.spec.js).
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
    assert_eq!(page.eval("() => !!window.editor.getModel().syntax?.client"), json!(true));
}

/// True when every name of `expected` is in the array `list` (Jest's `arrayContaining`).
fn contains_all(list: &Value, expected: &[&str]) -> bool {
    let items: Vec<&str> = list.as_array().unwrap().iter().filter_map(Value::as_str).collect();
    expected.iter().all(|e| items.contains(e))
}

e2e!(rust_outline_definition_references_and_rename_within_the_file, |page| {
    let src = "fn main() {\n    let count = 1;\n    count + 1;\n}\nfn other(count: i32) {}\n";
    open(page, src, "rust");
    let r = page.eval_with(
        r#"async (s) => {
            const model = window.editor.getModel();
            const link = model.syntax;
            const use = s.indexOf('count + 1');
            return {
              symbols: (await link.symbols()).map((x) => x.name),
              definition: await link.client.ask('definition', model, use),
              references: await link.client.ask('references', model, use),
              rename: await link.client.ask('rename', model, use, 0, 'total'),
              badName: await link.client.ask('rename', model, use, 0, 'two words'),
              completion: (await link.client.ask('completion', model, use + 2)).map((i) => i.label),
            };
        }"#,
        json!(src),
    );
    let decl = src.find("count").unwrap();
    assert_eq!(r["symbols"], json!(["main", "other"]));
    assert_eq!(r["definition"], json!([{ "start": decl, "end": decl + 5 }]));
    // The parameter of `other` is another `count`.
    assert_eq!(r["references"].as_array().unwrap().len(), 2);
    let texts: Vec<&Value> = r["rename"]["own"].as_array().unwrap().iter().map(|e| &e["text"]).collect();
    assert_eq!(texts, vec![&json!("total"), &json!("total")]);
    let bad = r["badName"]["own"].as_array().cloned().unwrap_or_default();
    assert_eq!(bad, Vec::<Value>::new());
    assert!(contains_all(&r["completion"], &["count", "main", "let", "match"]), "{}", r["completion"]);
});

e2e!(rust_f2_renames_through_the_built_in_provider, |page| {
    open(page, "fn f() {\n    let a = 1;\n    a + a;\n}\n", "rust");
    // The caret at the end of the `a` in `a + a`.
    page.eval("() => window.editor.setSelections([{ anchor: 29, head: 29 }])");
    page.press("F2");
    let input = page.locator(r#"input[aria-label="Rename"]"#);
    input.expect_value("a");
    input.fill("b");
    input.press("Enter");
    poll_eq(|| page.eval("() => window.editor.getValue()"), json!("fn f() {\n    let b = 1;\n    b + b;\n}\n"));
});

e2e!(rust_ctrl_space_lists_names_of_the_file_f12_on_a_method_call_goes_to_the_method, |page| {
    let src = "struct C;\nimpl C {\n    fn total(&self) -> u32 { 1 }\n}\nfn main() {\n    let c = C;\n    let total = c.total();\n    \n}\n";
    open(page, src, "rust");
    let blank = src.rfind("    \n").unwrap() + 4;
    page.eval_with("(o) => window.editor.setSelections([{ anchor: o, head: o }])", json!(blank));
    page.press("Control+Space");
    page.locator(r#"[role="listbox"]"#).expect_contains("total");
    page.press("Escape");
    let call = src.find("total()").unwrap() + 1;
    page.eval_with("(o) => window.editor.setSelections([{ anchor: o, head: o }])", json!(call));
    page.press("F12");
    let decl = src.find("total").unwrap();
    poll_eq(|| page.eval("() => window.editor.getSelections()[0].anchor"), json!(decl));
});

e2e!(rust_the_references_peek_marks_the_name_even_after_an_emoji_on_the_line, |page| {
    let src = "fn main() {\n    let total = 1;\n    let s = \"😀😀\"; print(total);\n}\n";
    open(page, src, "rust");
    // The page counts offsets in UTF-16 units, Rust in bytes: convert the byte index.
    let use_at = src.find("total)").unwrap();
    let utf16 = src[..use_at].encode_utf16().count();
    page.eval_with("(o) => window.editor.setSelections([{ anchor: o, head: o }])", json!(utf16));
    page.press("Shift+F12");
    let peek = page.locator(r#"[role="listbox"][aria-label="References"]"#);
    peek.expect_contains("2 references");
    peek.locator("b").expect_texts(&["total", "total"]);
});

e2e!(mermaid_colours_and_completion_from_its_service, |page| {
    let src = "graph LR\n  start[Go] --> check{Ok?}\n  check -->|no| start\n  ";
    open(page, src, "mermaid");
    let r = page.eval_with(
        r#"async (s) => {
            const model = window.editor.getModel();
            const link = model.syntax;
            const quads = await link.highlight(0, 3);
            const after = s.indexOf('graph ') + 6;
            return {
              tree: link.hasTree,
              styled: quads.length / 4,
              nodes: (await link.client.ask('completion', model, s.length)).map((i) => i.label).slice(0, 2),
              directions: (await link.client.ask('completion', model, after)).map((i) => i.label),
            };
        }"#,
        json!(src),
    );
    assert_eq!(r["tree"], json!(false));
    assert!(r["styled"].f() > 8.0, "{}", r["styled"]);
    assert_eq!(r["nodes"], json!(["start", "check"]));
    assert!(contains_all(&r["directions"], &["TD", "LR"]), "{}", r["directions"]);
});
