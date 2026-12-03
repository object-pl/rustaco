//! A model shown in two editors (split.spec.js).
use rustaco_e2e::prelude::*;

fn open(page: &Page) {
    page.goto("/split.html");
    page.wait_for_function("() => window.left && window.right");
    page.eval(r#"() => window.model.setValue('alpha\nbeta\ngamma')"#);
}

e2e!(typing_in_one_editor_shows_in_the_other_and_moves_its_cursor, |page| {
    open(page);
    page.eval(
        r#"() => {
            window.right.setSelections([{ anchor: 11, head: 11 }]); // start of "gamma"
            window.left.setSelections([{ anchor: 0, head: 0 }]);
            window.left.focus();
        }"#,
    );
    page.type_text(">> ");
    assert_eq!(page.eval("() => window.right.getValue()"), json!(">> alpha\nbeta\ngamma"));
    assert_eq!(page.eval("() => window.right.getSelections()"), json!([{ "anchor": 14, "head": 14 }]));
    assert_eq!(page.eval("() => window.left.getSelections()"), json!([{ "anchor": 3, "head": 3 }]));
});

e2e!(each_editor_keeps_its_own_selection, |page| {
    open(page);
    page.eval(
        r#"() => {
            window.left.setSelections([{ anchor: 0, head: 5 }]);
            window.right.setSelections([{ anchor: 6, head: 10 }]);
        }"#,
    );
    assert_eq!(page.eval("() => window.left.getSelections()"), json!([{ "anchor": 0, "head": 5 }]));
    assert_eq!(page.eval("() => window.right.getSelections()"), json!([{ "anchor": 6, "head": 10 }]));
});

e2e!(undo_in_the_other_editor_reverts_the_change_and_both_listeners_see_one_model, |page| {
    open(page);
    page.eval(
        r#"() => {
            window.changes = 0;
            window.model.onDidChangeContent(() => window.changes++);
            window.left.setSelections([{ anchor: 5, head: 5 }]);
            window.left.focus();
        }"#,
    );
    page.type_text("!");
    page.eval("() => window.right.focus()");
    page.press(&format!("{}+z", if MAC { "Meta" } else { "Control" }));
    assert_eq!(page.eval("() => window.left.getValue()"), json!("alpha\nbeta\ngamma"));
    assert_eq!(page.eval("() => window.changes"), json!(2));
});
