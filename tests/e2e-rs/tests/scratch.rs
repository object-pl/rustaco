use rustaco_e2e::prelude::*;

e2e!(scratch, |page| {
    page.goto("/");
    page.wait_for_function("() => window.editor");
    page.eval_with("(v) => { window.editor.setValue(v); window.editor.focus(); }", json!("abcdefghij\nsecond line\nthird line\n"));
    page.eval(r#"() => window.editor.setOptions({ fontFamily: '"Courier New", monospace', fontSize: 24 })"#);
    poll_eq(|| page.eval("() => window.editor.core.line_height()"), json!(36));
    let mut out = String::new();
    for x10 in (1700..=1900).step_by(10) {
        let x = x10 as f64 / 10.0;
        page.mouse_click(x, 54.0);
        out += &format!("{x}:{} ", page.eval("() => window.editor.getSelections()[0].head"));
    }
    eprintln!("SCRATCH {} {out}", page.kind.name());
});
