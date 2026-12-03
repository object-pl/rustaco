//! Model markers: owners, drawing, hover, F8 navigation, edits (markers.spec.js).
use rustaco_e2e::prelude::*;

const TEXT: &str = "alpha beta gamma\nsecond line\nthird line\n";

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

fn open_default(page: &Page) {
    open(page, TEXT, "markers-test");
}

fn markers(page: &Page, owner: Option<&str>) -> Vec<Value> {
    let v = page.eval_with(
        r#"async (o) => {
            const { getModelMarkers } = await import('/rustaco.js');
            return getModelMarkers(window.editor.getModel(), o ?? undefined);
        }"#,
        json!(owner),
    );
    v.as_array().cloned().unwrap_or_default()
}

fn set_markers(page: &Page, owner: &str, list: Value) {
    page.eval_with(
        r#"async ([o, l]) => {
            const { setModelMarkers, MarkerSeverity } = await import('/rustaco.js');
            const severities = { error: MarkerSeverity.Error, warning: MarkerSeverity.Warning, info: MarkerSeverity.Info, hint: MarkerSeverity.Hint };
            await setModelMarkers(window.editor.getModel(), o, l.map((m) => ({ ...m, severity: severities[m.severity] })));
        }"#,
        json!([owner, list]),
    );
}

fn set_cursor(page: &Page, offset: i64) {
    page.eval_with("(o) => window.editor.setSelections([{ anchor: o, head: o }])", json!(offset));
}

fn head(page: &Page) -> i64 {
    page.eval("() => window.editor.getSelections()[0].head").i()
}

const HOVER: &str = r#"[role="tooltip"][aria-label="Hover"]"#;

fn show_hover(page: &Page) {
    page.press(&format!("{MOD}+k"));
    page.press(&format!("{MOD}+i"));
}

/// The gutter pixel of the first line, as [r, g, b].
const GUTTER: &str = r#"() => {
    const e = window.editor;
    e.core.render(false);
    const lh = e.core.line_height();
    const dpr = window.devicePixelRatio || 1;
    const d = e.snapshot().getContext('2d').getImageData(Math.round(3 * dpr), Math.round((lh / 2) * dpr), 1, 1).data;
    return [d[0], d[1], d[2]];
}"#;

e2e!(markers_of_two_owners_coexist_an_empty_list_clears_one_owner, |page| {
    open_default(page);
    set_markers(
        page,
        "lint",
        json!([{ "severity": "error", "message": "bad alpha", "range": { "start": 0, "end": 5 }, "source": "lint", "code": "E1" }]),
    );
    set_markers(
        page,
        "style",
        json!([{ "severity": "warning", "message": "odd beta", "range": { "start": 6, "end": 10 } }]),
    );
    let all = markers(page, None);
    let rows: Vec<Value> = all
        .iter()
        .map(|m| json!([m["owner"], m["severity"], m["message"], m["range"]["start"], m["range"]["end"]]))
        .collect();
    assert_eq!(rows, vec![json!(["lint", 8, "bad alpha", 0, 5]), json!(["style", 4, "odd beta", 6, 10])]);
    assert_eq!(all[0]["source"], json!("lint"));
    assert_eq!(all[0]["code"], json!("E1"));

    // Setting one owner again replaces only its markers.
    set_markers(page, "lint", json!([{ "severity": "info", "message": "moved", "range": { "start": 11, "end": 16 } }]));
    let rows: Vec<Value> = markers(page, None).iter().map(|m| json!([m["owner"], m["message"]])).collect();
    assert_eq!(rows, vec![json!(["style", "odd beta"]), json!(["lint", "moved"])]);
    set_markers(page, "lint", json!([]));
    let owners: Vec<Value> = markers(page, None).iter().map(|m| m["owner"].clone()).collect();
    assert_eq!(owners, vec![json!("style")]);
    assert_eq!(markers(page, Some("lint")), Vec::<Value>::new());
    set_markers(page, "style", json!([]));
    assert_eq!(markers(page, None), Vec::<Value>::new());
});

e2e!(markers_draw_in_the_diagnostic_style_and_go_away_when_cleared, |page| {
    open_default(page);
    let before = page.eval(GUTTER);
    set_markers(page, "lint", json!([{ "severity": "error", "message": "bad", "range": { "start": 0, "end": 5 } }]));
    assert_eq!(page.eval(GUTTER), json!([0xf1, 0x4c, 0x4c]));
    set_markers(page, "lint", json!([]));
    assert_eq!(page.eval(GUTTER), before);
});

e2e!(hover_shows_the_marker_message_and_source_and_a_hover_provider_adds_its_text, |page| {
    open_default(page);
    set_markers(
        page,
        "lint",
        json!([{ "severity": "error", "message": "bad alpha", "range": { "start": 0, "end": 5 }, "source": "lint", "code": "E1" }]),
    );
    set_cursor(page, 2);
    show_hover(page);
    let hover = page.locator(HOVER);
    hover.expect_contains("bad alpha");
    hover.expect_contains("lint(E1)");
    page.press("Escape");
    hover.expect_hidden();

    // A provider answers for the same word: both texts show, the marker's first.
    page.eval(
        r#"async () => {
            const { languages } = await import('/rustaco.js');
            window.hoverProvider = languages.registerHoverProvider('markers-test', {
              provideHover: () => ({ contents: 'provider text', range: { start: 0, end: 5 } }),
            });
        }"#,
    );
    set_cursor(page, 3);
    show_hover(page);
    hover.expect_contains("bad alpha");
    hover.expect_contains("provider text");
    let text = hover.inner_text();
    assert!(text.find("bad alpha").unwrap() < text.find("provider text").unwrap(), "{text:?}");
    page.press("Escape");

    // Where no marker is, only the provider answers.
    set_cursor(page, 8);
    show_hover(page);
    hover.expect_contains("provider text");
    hover.expect_not_contains("bad alpha");
    page.eval("() => window.hoverProvider.dispose()");
});

e2e!(overlapping_markers_of_two_owners_show_both_messages, |page| {
    open_default(page);
    set_markers(page, "a", json!([{ "severity": "warning", "message": "from a", "range": { "start": 0, "end": 5 } }]));
    set_markers(page, "b", json!([{ "severity": "error", "message": "from b", "range": { "start": 2, "end": 8 } }]));
    set_cursor(page, 3);
    show_hover(page);
    let hover = page.locator(HOVER);
    hover.expect_contains("from a");
    hover.expect_contains("from b");
});

e2e!(f8_and_shift_f8_step_through_the_markers_and_wrap_around, |page| {
    open_default(page);
    set_markers(
        page,
        "a",
        json!([
            { "severity": "error", "message": "one", "range": { "start": 6, "end": 10 } },
            { "severity": "warning", "message": "three", "range": { "start": 29, "end": 33 } },
        ]),
    );
    set_markers(page, "b", json!([{ "severity": "info", "message": "two", "range": { "start": 17, "end": 23 } }]));
    set_cursor(page, 0);
    page.press("F8");
    assert_eq!(head(page), 6);
    page.locator(HOVER).expect_contains("one");
    page.press("F8");
    assert_eq!(head(page), 17);
    page.press("F8");
    assert_eq!(head(page), 29);
    page.press("F8");
    assert_eq!(head(page), 6);
    page.press("Shift+F8");
    assert_eq!(head(page), 29);
    page.press("Shift+F8");
    assert_eq!(head(page), 17);
});

e2e!(markers_move_with_edits, |page| {
    open_default(page);
    set_markers(
        page,
        "lint",
        json!([{ "severity": "error", "message": "beta is wrong", "range": { "start": 6, "end": 10 } }]),
    );
    set_cursor(page, 0);
    page.type_text(">>> ");
    let m = &markers(page, None)[0];
    assert_eq!([m["range"]["start"].i(), m["range"]["end"].i()], [10, 14]);
    set_cursor(page, 12);
    show_hover(page);
    page.locator(HOVER).expect_contains("beta is wrong");
});

e2e!(ranges_are_clamped_to_the_text_and_an_empty_range_covers_one_char, |page| {
    open(page, "abc", "markers-test");
    set_markers(
        page,
        "lint",
        json!([{ "severity": "hint", "message": "past the end", "range": { "start": 1, "end": 99 } }]),
    );
    let ranges: Vec<Value> =
        markers(page, None).iter().map(|m| json!([m["range"]["start"], m["range"]["end"]])).collect();
    assert_eq!(ranges, vec![json!([1, 3])]);
    set_markers(
        page,
        "empty",
        json!([{ "severity": "info", "message": "empty range", "range": { "start": 1, "end": 1 } }]),
    );
    let ranges: Vec<Value> =
        markers(page, Some("empty")).iter().map(|m| json!([m["range"]["start"], m["range"]["end"]])).collect();
    assert_eq!(ranges, vec![json!([1, 2])]);
});

e2e!(markers_show_in_every_editor_of_the_model, |page| {
    open_default(page);
    page.eval(
        r#"async () => {
            const { createEditor } = await import('/rustaco.js');
            const host = document.createElement('div');
            host.style.cssText = 'position:fixed;right:0;top:0;width:300px;height:200px';
            document.body.append(host);
            window.second = await createEditor(host, { model: window.editor.getModel() });
        }"#,
    );
    set_markers(
        page,
        "lint",
        json!([{ "severity": "error", "message": "seen twice", "range": { "start": 0, "end": 5 } }]),
    );
    let gutter = |name: &str| {
        page.eval_with(
            r#"(n) => {
                const e = window[n] ?? window.editor;
                e.core.render(false);
                const dpr = window.devicePixelRatio || 1;
                const d = e.snapshot().getContext('2d').getImageData(Math.round(3 * dpr), Math.round((e.core.line_height() / 2) * dpr), 1, 1).data;
                return [d[0], d[1], d[2]];
            }"#,
            json!(name),
        )
    };
    assert_eq!(gutter("editor"), json!([0xf1, 0x4c, 0x4c]));
    assert_eq!(gutter("second"), json!([0xf1, 0x4c, 0x4c]));
});
