//! Completion from JS providers and the words of the file (providers.spec.js).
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
}

fn value(page: &Page) -> String {
    page.eval("() => window.editor.getValue()").s().to_string()
}

e2e!(completion_from_a_js_provider_fuzzy_filter_docs_snippet_with_tab_stops, |page| {
    open(page, "", "demo");
    page.eval(
        r#"async () => {
            const { languages, CompletionItemKind } = await import('/rustaco.js');
            window.disposeCompletion = languages.registerCompletionItemProvider('demo', {
              provideCompletionItems: () => [
                { label: 'forEach', kind: CompletionItemKind.Method, detail: 'array method', documentation: 'Calls a function for each item.' },
                { label: 'format', kind: CompletionItemKind.Function },
                { label: 'for loop', kind: CompletionItemKind.Snippet, insertText: 'for (let ${1:i} = 0; $1 < ${2:n}; $1++) {\n\t$0\n}', isSnippet: true, filterText: 'for' },
              ],
            });
        }"#,
    );
    page.type_text("fE");
    let list = page.locator(r#"[role="listbox"][aria-label="Suggestions"]"#);
    list.expect_visible();
    list.locator(r#"[role="option"]"#).expect_count(1);
    list.expect_contains("Calls a function for each item.");
    page.press("Enter");
    assert_eq!(value(page), "forEach");
    list.expect_hidden();

    page.eval("() => window.editor.setValue('')");
    page.type_text("for");
    list.locator(r#"[role="option"]"#).first().expect_contains("for loop");
    page.press("Enter");
    assert_eq!(value(page), "for (let i = 0; i < n; i++) {\n    \n}");
    page.type_text("k");
    assert_eq!(value(page), "for (let k = 0; k < n; k++) {\n    \n}");
    page.press("Tab");
    page.type_text("10");
    page.press("Tab");
    page.type_text("body");
    assert_eq!(value(page), "for (let k = 0; k < 10; k++) {\n    body\n}");
    page.eval("() => window.disposeCompletion.dispose()");
});

e2e!(without_a_provider_completion_offers_the_words_of_the_file, |page| {
    open(page, "alphabet alpine\n", "plaintext");
    page.eval("() => window.editor.setSelections([{ anchor: 16, head: 16 }])");
    page.type_text("alp");
    page.locator(r#"[role="listbox"] [role="option"]"#).expect_count(2);
    page.press("ArrowDown");
    page.press("Tab");
    let text = value(page);
    assert!(text == "alphabet alpine\nalphabet" || text == "alphabet alpine\nalpine", "got {text:?}");
});

e2e!(choice_stops_of_a_snippet_show_their_options, |page| {
    open(page, "", "demo");
    page.eval("() => window.editor.insertSnippet('let x = ${1|true,false|};$0')");
    page.locator(r#"[role="listbox"] [role="option"]"#).expect_count(2);
    page.press("ArrowDown");
    page.press("Enter");
    assert_eq!(value(page), "let x = false;");
});
