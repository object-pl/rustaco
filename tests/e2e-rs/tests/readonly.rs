//! The read-only option (readonly.spec.js).
use rustaco_e2e::prelude::*;

const TEXT: &str = "one two\nthree four\n";

fn open(page: &Page, read_only: bool, value: &str) {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    page.eval_with(
        r#"async ([v, ro]) => {
            const e = window.editor;
            e.setValue(v);
            await e.getModel().setLanguage('readonly-test');
            e.setOptions({ readOnly: ro });
            e.focus();
        }"#,
        json!([value, read_only]),
    );
}

fn value(page: &Page) -> String {
    page.eval("() => window.editor.getValue()").s().to_string()
}

fn selection(page: &Page) -> Value {
    page.eval("() => window.editor.getSelections()[0]")
}

fn set_selection(page: &Page, anchor: i64, head: i64) {
    page.eval_with("([a, h]) => window.editor.setSelections([{ anchor: a, head: h }])", json!([anchor, head]));
}

fn clipboard_event(page: &Page, kind: &str, text: &str) -> Value {
    page.eval_with(
        r#"([t, s]) => {
            const data = new DataTransfer();
            if (s) data.setData('text/plain', s);
            const event = new ClipboardEvent(t, { clipboardData: data, bubbles: true, cancelable: true });
            window.editor.input.dispatchEvent(event);
            return data.getData('text/plain');
        }"#,
        json!([kind, text]),
    )
}

e2e!(typing_deleting_enter_tab_paste_cut_undo_and_edit_commands_do_nothing, |page| {
    open(page, false, TEXT);
    // One real edit first, so undo has something to undo.
    set_selection(page, 0, 0);
    page.type_text("x");
    assert_eq!(value(page), "xone two\nthree four\n");
    page.eval("() => window.editor.setOptions({ readOnly: true })");

    set_selection(page, 3, 3);
    page.type_text("abc");
    page.press("Backspace");
    page.press("Delete");
    page.press("Enter");
    page.press("Tab");
    page.press(&format!("{MOD}+z"));
    page.press(&format!("{MOD}+Shift+z"));
    page.press(&format!("{MOD}+/"));
    page.press("Alt+ArrowDown");
    page.press(&format!("{MOD}+Shift+k"));
    page.press(&format!("{MOD}+Backspace"));
    assert_eq!(value(page), "xone two\nthree four\n");
    assert_eq!(selection(page), json!({ "anchor": 3, "head": 3 }));

    clipboard_event(page, "paste", "pasted");
    set_selection(page, 0, 4);
    clipboard_event(page, "cut", "");
    assert_eq!(value(page), "xone two\nthree four\n");
    assert_eq!(page.eval("() => window.editor.runCommand('undo')"), json!(true));
    assert_eq!(value(page), "xone two\nthree four\n");
    page.eval("() => window.editor.insertSnippet('snippet')");
    assert_eq!(value(page), "xone two\nthree four\n");
});

e2e!(selection_copy_navigation_find_and_hover_keep_working, |page| {
    open(page, true, TEXT);
    page.eval(
        r#"async () => {
            const { languages } = await import('/rustaco.js');
            window.hoverProvider = languages.registerHoverProvider('readonly-test', {
              provideHover: () => ({ contents: 'still hovering' }),
            });
        }"#,
    );
    set_selection(page, 0, 0);
    page.press("ArrowRight");
    page.press("ArrowDown");
    assert_eq!(selection(page)["head"], json!(9));
    page.press("Shift+End");
    assert_eq!(selection(page), json!({ "anchor": 9, "head": 18 }));
    page.press(&format!("{MOD}+a"));
    assert_eq!(selection(page), json!({ "anchor": 0, "head": 19 }));

    // Copy still works: the text the copy event writes, and the clipboard event itself.
    assert_eq!(page.eval("() => window.editor.core.copy()"), json!(TEXT));
    clipboard_event(page, "copy", "");

    assert_eq!(page.eval("() => window.editor.find('o')"), json!(3));
    assert_eq!(page.eval("() => window.editor.findNext()"), json!(true));

    set_selection(page, 2, 2);
    page.press(&format!("{MOD}+k"));
    page.press(&format!("{MOD}+i"));
    page.locator(r#"[role="tooltip"][aria-label="Hover"]"#).expect_contains("still hovering");
    page.eval("() => window.hoverProvider.dispose()");
});

e2e!(set_options_switches_it_on_and_off_the_textarea_says_aria_readonly, |page| {
    open(page, true, TEXT);
    let aria = || page.eval("() => window.editor.input.getAttribute('aria-readonly')");
    assert_eq!(aria(), json!("true"));
    set_selection(page, 0, 0);
    page.type_text("x");
    assert_eq!(value(page), TEXT);
    page.eval("() => window.editor.setOptions({ readOnly: false })");
    assert_eq!(aria(), json!("false"));
    page.type_text("x");
    assert_eq!(value(page), format!("x{TEXT}"));
    page.eval("() => window.editor.setOptions({ readOnly: true })");
    page.type_text("y");
    assert_eq!(value(page), format!("x{TEXT}"));
    // Programmatic changes are not the user's.
    page.eval("() => window.editor.setValue('replaced')");
    assert_eq!(value(page), "replaced");
});

e2e!(the_create_editor_option_and_a_second_editor_on_the_same_model, |page| {
    open(page, false, TEXT);
    page.eval(
        r#"async () => {
            const { createEditor } = await import('/rustaco.js');
            const host = document.createElement('div');
            host.style.cssText = 'position:fixed;right:0;top:0;width:300px;height:200px';
            document.body.append(host);
            window.second = await createEditor(host, { model: window.editor.getModel(), readOnly: true });
        }"#,
    );
    // The second editor is read-only; the first one still edits the shared model.
    page.eval("() => window.second.focus()");
    set_selection(page, 0, 0);
    page.type_text("z");
    assert_eq!(value(page), TEXT);
    page.eval("() => window.editor.focus()");
    page.type_text("z");
    assert_eq!(value(page), format!("z{TEXT}"));
});

/// Brightness of the canvas at the middle of line `line` (0-based, no scrolling), far right of the text.
fn line_shade(page: &Page, line: i64) -> i64 {
    page.eval_with(
        r#"(n) => {
            const e = window.editor;
            e.setSelections([{ anchor: 0, head: 0 }]);
            e.core.render(false);
            const h = e.core.line_height();
            const y = e.core.caret_y() + h * (n + 0.5);
            const dpr = window.devicePixelRatio || 1;
            const d = e.snapshot().getContext('2d').getImageData(Math.round(300 * dpr), Math.round(y * dpr), 1, 1).data;
            return d[0] + d[1] + d[2];
        }"#,
        json!(line),
    )
    .i()
}

e2e!(render_line_highlight_none_leaves_the_caret_line_unfilled_also_read_only, |page| {
    open(page, true, "one\ntwo\nthree\n");
    let filled = line_shade(page, 0) != line_shade(page, 1);
    assert!(filled, "default: the caret line is filled");
    page.eval("() => window.editor.setOptions({ renderLineHighlight: 'none' })");
    assert_eq!(line_shade(page, 0), line_shade(page, 1));
    page.eval("() => window.editor.setOptions({ renderLineHighlight: 'line' })");
    assert_ne!(line_shade(page, 0), line_shade(page, 1));
});
