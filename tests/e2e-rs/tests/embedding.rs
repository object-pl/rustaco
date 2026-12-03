//! The editor under a strict Content Security Policy and inside Shadow DOM (embedding.spec.js).
use rustaco_e2e::prelude::*;

e2e!(works_under_a_strict_content_security_policy, |page| {
    page.goto("/csp.html");
    page.wait_for_function("() => window.editor");
    page.eval("() => window.editor.focus()");
    page.type_text("// ok");
    assert_eq!(page.eval("() => window.editor.getValue()"), json!("// okfn main() {}\n"));
    page.press("Control+f");
    page.type_text("main");
    page.locator("[data-count]").expect_text("1 of 1");
    assert_eq!(page.eval("() => window.violations"), json!([]));
});

e2e!(works_inside_shadow_dom, |page| {
    page.goto("/shadow.html");
    page.wait_for_function("() => window.editor");
    let host = page.locator("#host").bounding_box();
    page.mouse_click(host.x + 300.0, host.y + 10.0);
    page.press("End");
    page.type_text("!");
    assert_eq!(page.eval("() => window.editor.getValue()"), json!("one two one!\n"));
    // The textarea inside the shadow root mirrors the line for screen readers.
    poll_eq(
        || {
            page.eval(
                r#"() => {
                    const t = document.getElementById('host').shadowRoot.querySelector('textarea');
                    return [t.value, t.selectionStart];
                }"#,
            )
        },
        json!(["one two one!", 12]),
    );
    page.press("Control+f");
    page.type_text("one");
    page.locator("#host").locator("[data-count]").expect_contains("of 2");
});
