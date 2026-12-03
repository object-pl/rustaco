//! The diff editor (diff.spec.js).
use rustaco_e2e::prelude::*;

fn open(page: &Page, original: &str, modified: &str, inline: bool) {
    page.goto("/diff.html");
    page.wait_for_function("() => window.diff");
    page.eval_with(
        r#"async ([a, b, inl]) => {
            const { createDiffEditor } = await import('/diff.js');
            window.diff.dispose();
            window.diff = await createDiffEditor(document.getElementById('root'), { original: a, modified: b, inline: inl });
        }"#,
        json!([original, modified, inline]),
    );
}

const ORIGINAL: &str = "a\nb\nc\nd\ne\n";
const MODIFIED: &str = "a\nB\nc\nx\ny\nd\ne\n";

e2e!(side_by_side_changes_fillers_that_align_the_sides_synchronised_scrolling, |page| {
    open(page, ORIGINAL, MODIFIED, false);
    let changes = page.eval("() => window.diff.changes.map((c) => [c.original, c.modified])");
    assert_eq!(
        changes,
        json!([
            [{ "start": 1, "end": 2 }, { "start": 1, "end": 2 }],
            [{ "start": 3, "end": 3 }, { "start": 3, "end": 5 }],
        ])
    );
    // `d` sits at the same height on both sides thanks to the filler on the left.
    let tops = page.eval(
        r#"() => {
            const d = window.diff;
            const y = (e, offset) => { e.core.render(false); return e.core.positionOf(offset)[1]; };
            return [y(d.originalEditor, 'a\nb\nc\n'.length), y(d.modifiedEditor, 'a\nB\nc\nx\ny\n'.length)];
        }"#,
    );
    assert_eq!(tops[0], tops[1]);
    // The changed char inside line 2 is marked on both sides.
    assert_eq!(
        page.eval("() => window.diff.changes[0].inner"),
        json!([{ "original": { "start": 2, "end": 3 }, "modified": { "start": 2, "end": 3 } }])
    );

    page.eval("() => window.diff.modifiedEditor.setScrollTop(30)");
    let modified_top = page.eval("() => window.diff.modifiedEditor.getScrollTop()");
    poll_eq(|| page.eval("() => window.diff.originalEditor.getScrollTop()"), modified_top);
});

e2e!(edits_recompute_the_diff_navigation_and_reverting_a_change, |page| {
    open(page, ORIGINAL, MODIFIED, false);
    page.eval("() => window.diff.revertChange(0)");
    poll_eq(|| page.eval("() => window.diff.changes.length"), json!(1));
    assert_eq!(page.eval("() => window.diff.modifiedModel.getValue()"), json!("a\nb\nc\nx\ny\nd\ne\n"));
    page.eval("() => window.diff.goToChange(true)");
    let head = page.eval("() => window.diff.modifiedEditor.getSelections()[0].head");
    assert_eq!(head, json!("a\nb\nc\n".len()));
    page.eval("() => window.diff.revertChange(0)");
    poll_eq(|| page.eval("() => window.diff.changes.length"), json!(0));
    assert_eq!(page.eval("() => window.diff.modifiedModel.getValue()"), json!(ORIGINAL));
});

e2e!(inline_view_shows_deleted_lines_between_the_lines, |page| {
    open(page, "keep\nold one\nold two\nend\n", "keep\nnew\nend\n", true);
    page.locator(r#"[role="region"][aria-label="Deleted lines"]"#).expect_text("old oneold two");
    assert!(page.eval("() => window.diff.originalEditor").missing());
});

e2e!(unchanged_stretches_collapse, |page| {
    let lines: Vec<String> = (0..40).map(|i| format!("line {i}")).collect();
    let changed: Vec<String> =
        lines.iter().enumerate().map(|(i, l)| if i == 20 { "changed".to_string() } else { l.clone() }).collect();
    open(page, &format!("{}\n", lines.join("\n")), &format!("{}\n", changed.join("\n")), false);
    page.eval("() => window.diff.collapseUnchanged(3)");
    let visible = page.eval("() => Array.from(window.diff.modifiedEditor.core.visibleLines())");
    // Line 0 heads the first fold; 17..23 stay around the change; 24 heads the last fold.
    assert_eq!(visible, json!([0, 1, 17, 25]));
});

e2e!(perf_a_diff_of_two_100k_line_files_completes_in_the_worker_under_a_second, |page| {
    page.goto("/diff.html");
    page.wait_for_function("() => window.diff");
    let ms = page
        .eval(
            r#"async () => {
                const { createModel } = await import('/rustaco.js');
                const a = Array.from({ length: 100_000 }, (_, i) => `let value_${i} = compute(${i});`).join('\n');
                const b = Array.from({ length: 100_000 }, (_, i) => (i % 100 === 7 ? `let changed_${i} = other(${i});` : `let value_${i} = compute(${i});`)).join('\n');
                const ma = await createModel(a);
                const mb = await createModel(b);
                const la = ma.workerLink();
                const lb = mb.workerLink();
                await la.diff(lb, { budget: 5000 }); // the first call also sends both texts over
                const t = performance.now();
                const r = await la.diff(lb, { budget: 5000 });
                window.bigDiffChanges = r.flat[1];
                return performance.now() - t;
            }"#,
        )
        .f();
    println!("diff of two 100k-line files in the worker: {ms:.0} ms");
    assert_eq!(page.eval("() => window.bigDiffChanges"), json!(1000));
    assert!(ms < 1000.0, "{ms} ms");
});

e2e!(alt_f5_and_shift_alt_f5_step_through_the_changes_add_command_binds_host_commands, |page| {
    open(page, ORIGINAL, MODIFIED, false);
    let line = || {
        page.eval(
            r#"() => {
                const e = window.diff.modifiedEditor;
                return window.diff.modifiedModel.positionAt(e.core.selections()[1]).line;
            }"#,
        )
    };
    page.eval(
        r#"() => {
            const e = window.diff.modifiedEditor;
            e.setSelections([{ anchor: 0, head: 0 }]);
            e.focus();
        }"#,
    );
    page.press("Alt+F5");
    assert_eq!(line(), json!(1));
    page.press("Alt+F5");
    assert_eq!(line(), json!(3));
    page.press("Shift+Alt+F5");
    assert_eq!(line(), json!(1));

    let ran = page.eval(
        r#"() => {
            const e = window.diff.modifiedEditor;
            let n = 0;
            const d = e.addCommand('host.count', () => { n++; });
            e.runCommand('host.count');
            d.dispose();
            e.runCommand('host.count');
            return n;
        }"#,
    );
    assert_eq!(ran, json!(1));
});
