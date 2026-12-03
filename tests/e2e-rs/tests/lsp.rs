//! The browser LSP client against the fake server in `src/lsp.rs` (lsp.spec.js).
use rustaco_e2e::prelude::*;

/// An editor attached over WebSocket to the fake language server as `language_id`.
fn open(page: &Page, value: &str, language_id: &str) {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    page.eval_with(
        r#"async ([v, id, url]) => {
            const { connectLanguageServer, webSocketTransport } = await import('/lsp.js');
            const e = window.editor;
            e.setValue(v);
            await e.getModel().setLanguage(id);
            window.lsp = await connectLanguageServer({ transport: webSocketTransport(url), languageId: id });
            window.lsp.attach(e.getModel(), `file:///${id}-${Math.random().toString(36).slice(2)}.txt`);
            e.focus();
        }"#,
        json!([value, language_id, page.lsp_url()]),
    );
}

fn value(page: &Page) -> Value {
    page.eval("() => window.editor.getValue()")
}

e2e!(a_server_over_websocket_sync_diagnostics_hover_completion_definition_rename, |page| {
    // Each browser gets its own language id, so their providers and documents stay apart.
    let id = format!("lsp-{}", page.kind.name());
    open(page, "alpha beta\nalpha TODO\n", &id);

    // Diagnostics arrive as squiggles; their message joins the hover.
    poll_eq(|| page.eval("() => window.lsp.docs.get(window.editor.getModel()).diagnostics?.length"), json!(1));
    // They are the model's markers, owned by the client, so F8 and the marker hover cover them.
    poll(
        "the diagnostic as a marker",
        || {
            page.eval(
                r#"async () => {
                    const { getModelMarkers } = await import('/rustaco.js');
                    return getModelMarkers(window.editor.getModel()).map((m) => [m.owner.startsWith('lsp:'), m.message]);
                }"#,
            )
        },
        |v| {
            v.as_array().is_some_and(|a| {
                a.len() == 1 && a[0][0] == json!(true) && a[0][1].as_str().is_some_and(|m| m.contains("TODO"))
            })
        },
    );

    // Edits reach the server incrementally: a new TODO is reported.
    page.eval("() => window.editor.setSelections([{ anchor: 0, head: 0 }])");
    page.type_text("TODO ");
    poll_eq(|| page.eval("() => window.lsp.docs.get(window.editor.getModel()).diagnostics?.length"), json!(2));

    page.eval("() => window.editor.setSelections([{ anchor: 6, head: 6 }])");
    page.press(&format!("{MOD}+k"));
    page.press(&format!("{MOD}+i"));
    page.locator(r#"[role="tooltip"][aria-label="Hover"]"#).expect_contains("alpha has 5 letters");

    page.eval("() => window.editor.setSelections([{ anchor: 0, head: 0 }])");
    page.press("Escape");
    page.press(&format!("{MOD}+End"));
    page.type_text("serv");
    let list = page.locator(r#"[role="listbox"][aria-label="Suggestions"]"#);
    list.expect_contains("serverItem");
    list.expect_contains("From the server.");
    page.press("Enter");
    poll_eq(|| value(page), json!("TODO alpha beta\nalpha TODO\nserverItem()"));

    // Definition: the first `alpha`; rename changes every one.
    let second = "TODO alpha beta\n".len() + 2;
    page.eval_with("(o) => window.editor.setSelections([{ anchor: o, head: o }])", json!(second));
    page.press("F12");
    poll_eq(|| page.eval("() => window.editor.getSelections()[0]"), json!({ "anchor": 5, "head": 10 }));
    page.press("F2");
    let input = page.locator(r#"input[aria-label="Rename"]"#);
    input.fill("gamma");
    input.press("Enter");
    poll_eq(|| value(page), json!("TODO gamma beta\ngamma TODO\nserverItem()"));
    page.eval("() => window.lsp.dispose()");
});
