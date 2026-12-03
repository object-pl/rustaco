//! Typing, keyboard commands, mouse, clipboard, find, folding, decorations, IME and the other
//! things a user does in the editor (editing.spec.js).
use rustaco_e2e::prelude::*;

/// The modifier of word-wise movement and deletion.
const WORD: &str = if MAC { "Alt" } else { "Control" };

fn open(page: &Page, value: &str) {
    page.goto("/");
    page.wait_for_function("() => window.editor");
    page.eval_with("(v) => { window.editor.setValue(v); window.editor.focus(); }", json!(value));
}

fn value(page: &Page) -> String {
    page.eval("() => window.editor.getValue()").s().to_string()
}

fn selections(page: &Page) -> Value {
    page.eval("() => window.editor.getSelections()")
}

fn set_cursor(page: &Page, offsets: &[i64]) {
    page.eval_with("(o) => window.editor.setSelections(o.map((p) => ({ anchor: p, head: p })))", json!(offsets));
}

fn canvas(page: &Page) -> Rect {
    page.locator("canvas").first().bounding_box()
}

/// Canvas-relative point of the caret at `offset`, taken from the editor's own layout.
fn caret_point(page: &Page, offset: i64) -> (f64, f64) {
    let p = page.eval_with(
        r#"(o) => {
            const e = window.editor;
            e.setSelections([{ anchor: o, head: o }]);
            e.core.render(true);
            return { x: e.core.caret_x() + 1, y: e.core.caret_y() + e.core.line_height() / 2 };
        }"#,
        json!(offset),
    );
    (p["x"].f(), p["y"].f())
}

fn sel(anchor: i64, head: i64) -> Value {
    json!({ "anchor": anchor, "head": head })
}

e2e!(typing_then_undo_removes_the_typed_word_in_one_step, |page| {
    open(page, "");
    page.type_text("hello");
    page.press("Enter");
    page.type_text("world");
    assert_eq!(value(page), "hello\nworld");
    page.press(&format!("{MOD}+z"));
    assert_eq!(value(page), "hello\n");
    page.press(&format!("{MOD}+z"));
    page.press(&format!("{MOD}+z"));
    assert_eq!(value(page), "");
    page.press(&format!("{MOD}+Shift+z"));
    assert_eq!(value(page), "hello");
});

e2e!(enter_keeps_the_indentation_of_the_current_line, |page| {
    open(page, "    let x = 1;");
    page.press("End");
    page.press("Enter");
    page.type_text("y");
    assert_eq!(value(page), "    let x = 1;\n    y");
});

e2e!(typing_with_several_cursors, |page| {
    open(page, "a\nb\nc");
    set_cursor(page, &[1, 3, 5]);
    page.type_text("!");
    assert_eq!(value(page), "a!\nb!\nc!");
    assert_eq!(selections(page).as_array().unwrap().len(), 3);
});

e2e!(keyboard_adds_a_cursor_below, |page| {
    open(page, "abc\nabc");
    set_cursor(page, &[1]);
    page.press(&format!("{MOD}+Alt+ArrowDown"));
    page.type_text("X");
    assert_eq!(value(page), "aXbc\naXbc");
});

e2e!(word_navigation_and_deletion, |page| {
    open(page, "let value = compute();");
    set_cursor(page, &[0]);
    page.press(&format!("{WORD}+ArrowRight"));
    page.press(&format!("{WORD}+ArrowRight"));
    assert_eq!(selections(page)[0]["head"], json!(9));
    page.press(&format!("{WORD}+Backspace"));
    assert_eq!(value(page), "let  = compute();");
});

e2e!(click_places_the_caret_double_click_selects_a_word_shift_click_extends, |page| {
    open(page, "alpha beta gamma\nsecond line");
    let canvas = page.locator("canvas").first();
    let at7 = caret_point(page, 7);
    let at2 = caret_point(page, 2);
    let at20 = caret_point(page, 20);

    canvas.click_at(at7.0, at7.1);
    assert_eq!(selections(page), json!([sel(7, 7)]));

    canvas.dblclick_at(at7.0, at7.1);
    assert_eq!(selections(page), json!([sel(6, 10)]));

    canvas.click_at(at2.0, at2.1);
    canvas.click_with(Click { position: Some(at20), modifiers: &["Shift"], ..Click::default() });
    assert_eq!(selections(page), json!([sel(2, 20)]));
});

e2e!(drag_selects_text, |page| {
    open(page, "alpha beta gamma");
    let b = canvas(page);
    let from = caret_point(page, 1);
    let to = caret_point(page, 9);
    page.mouse_move(b.x + from.0, b.y + from.1);
    page.mouse_down();
    page.mouse_move_steps(b.x + to.0, b.y + to.1, 5);
    page.mouse_up();
    assert_eq!(selections(page), json!([sel(1, 9)]));
});

e2e!(clipboard_events_copy_cut_and_paste_through_the_editor, skip firefox "synthetic clipboard events are read-only in Firefox", |page| {
    open(page, "one two");
    page.eval("() => window.editor.setSelections([{ anchor: 0, head: 3 }])");
    let copied = page.eval(
        r#"() => {
            const dt = new DataTransfer();
            window.editor.input.dispatchEvent(new ClipboardEvent('copy', { clipboardData: dt, bubbles: true, cancelable: true }));
            return dt.getData('text/plain');
        }"#,
    );
    assert_eq!(copied, json!("one"));

    page.eval(
        r#"() => {
            const dt = new DataTransfer();
            window.editor.input.dispatchEvent(new ClipboardEvent('cut', { clipboardData: dt, bubbles: true, cancelable: true }));
        }"#,
    );
    assert_eq!(value(page), " two");

    set_cursor(page, &[4]);
    page.eval(
        r#"() => {
            const dt = new DataTransfer();
            dt.setData('text/plain', '!');
            window.editor.input.dispatchEvent(new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }));
        }"#,
    );
    assert_eq!(value(page), " two!");
});

e2e!(change_listener_fires_once_per_edit, |page| {
    open(page, "");
    page.eval("() => { window.changes = 0; window.editor.onDidChangeContent(() => window.changes++); }");
    page.type_text("abc");
    page.press("ArrowLeft");
    assert_eq!(page.eval("() => window.changes"), json!(3));
});

e2e!(perf_a_keystroke_in_a_200k_line_file_stays_fast, |page| {
    open(page, "");
    let ms = page
        .eval(
            r#"() => {
                const e = window.editor;
                e.setValue(Array.from({ length: 200_000 }, (_, i) => `line ${i} with some text`).join('\n'));
                e.setSelections([{ anchor: 2_000_000, head: 2_000_000 }]);
                // The best of three rounds: the browsers of the other projects run at the same time.
                let best = Infinity;
                for (let round = 0; round < 3; round++) {
                  const t = performance.now();
                  for (let i = 0; i < 100; i++) { e.core.insert_text('x'); e.core.render(true); }
                  best = Math.min(best, (performance.now() - t) / 100);
                }
                return best;
            }"#,
        )
        .f();
    println!("keystroke in a 200k-line file: {ms:.2} ms");
    assert!(ms < 5.0, "{ms} ms");
});

e2e!(keymap_commands_comments_line_moves_auto_closing_ctrl_d, |page| {
    open(page, "foo bar\nfoo baz");
    page.eval("async () => { await window.editor.getModel().setLanguage('rust'); window.editor.focus(); }");
    set_cursor(page, &[0]);
    page.press(&format!("{MOD}+/"));
    assert_eq!(value(page), "// foo bar\nfoo baz");
    page.press(&format!("{MOD}+/"));
    page.press("Alt+ArrowDown");
    assert_eq!(value(page), "foo baz\nfoo bar");
    set_cursor(page, &[0]);
    page.press(&format!("{MOD}+d"));
    page.press(&format!("{MOD}+d"));
    page.type_text("qux");
    assert_eq!(value(page), "qux baz\nqux bar");
    page.press("End");
    page.type_text("(");
    assert_eq!(value(page), "qux baz()\nqux bar()");
    page.type_text(")");
    assert_eq!(value(page), "qux baz()\nqux bar()");
});

e2e!(chords_and_custom_keybindings, |page| {
    open(page, "a  \nb\t");
    page.press(&format!("{MOD}+k"));
    page.press(&format!("{MOD}+x"));
    assert_eq!(value(page), "a\nb");
    page.eval(
        "() => window.editor.addKeybindings([{ key: 'ctrl+shift+u', command: 'editor.action.transformToUppercase' }])",
    );
    page.eval("() => window.editor.setSelections([{ anchor: 0, head: 3 }])");
    page.press("Control+Shift+u");
    assert_eq!(value(page), "A\nB");
});

e2e!(find_highlights_matches_f3_moves_between_them_replace_works_with_regex_groups, |page| {
    open(page, "let a = 1;\nlet b = 22;\nconst c = 333;");
    assert_eq!(page.eval("() => window.editor.find('let')"), json!(2));
    set_cursor(page, &[0]);
    page.press("F3");
    assert_eq!(selections(page), json!([sel(0, 3)]), "the match at the cursor comes first");
    page.press("F3");
    assert_eq!(selections(page), json!([sel(11, 14)]));
    page.press("F3");
    assert_eq!(selections(page), json!([sel(0, 3)]), "wraps around");
    page.press("Shift+F3");
    assert_eq!(selections(page), json!([sel(11, 14)]));

    assert_eq!(page.eval(r"() => window.editor.find('(\\w) = (\\d+)', { regex: true })"), json!(3));
    assert_eq!(page.eval("() => window.editor.replaceAll('$2 = $1')"), json!(3));
    assert_eq!(value(page), "let 1 = a;\nlet 22 = b;\nconst 333 = c;");
    page.press(&format!("{MOD}+z"));
    assert_eq!(value(page), "let a = 1;\nlet b = 22;\nconst c = 333;", "replace all is one undo step");

    assert_eq!(page.eval("() => window.editor.find('(', { regex: true })"), json!(-1));
    assert_eq!(page.eval("() => { window.editor.find('let'); return window.editor.selectAllMatches(); }"), json!(2));
    assert_eq!(selections(page).as_array().unwrap().len(), 2);
});

e2e!(shift_alt_drag_selects_a_column_ctrl_u_undoes_cursor_changes, |page| {
    open(page, "abcdef\nab\nabcdef");
    let b = canvas(page);
    let from = caret_point(page, 1);
    let to = caret_point(page, 14); // third line, column 4
    page.key_down("Shift");
    page.key_down("Alt");
    page.mouse_move(b.x + from.0, b.y + from.1);
    page.mouse_down();
    page.mouse_move_steps(b.x + to.0, b.y + to.1, 5);
    page.mouse_up();
    page.key_up("Alt");
    page.key_up("Shift");
    let sels = selections(page);
    let list = sels.as_array().unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[0], sel(11, 14), "the primary selection is on the head line");
    assert!(list.contains(&sel(8, 9)), "the short line is clipped at its end");
    page.type_text("X");
    assert_eq!(value(page), "aXef\naX\naXef");

    set_cursor(page, &[0]);
    page.press(&format!("{MOD}+d"));
    page.press(&format!("{MOD}+u"));
    assert_eq!(selections(page), json!([sel(0, 0)]));
});

e2e!(folding_hides_lines_carets_step_over_folds_the_gutter_marker_unfolds, |page| {
    open(page, "fn a() {\n    one\n    two\n}\nlast");
    page.eval("() => window.editor.refreshFolding()"); // otherwise computed once typing pauses
    set_cursor(page, &[12]);
    if MOD == "Control" {
        page.press("Control+Shift+BracketLeft");
    } else {
        page.eval("() => window.editor.runCommand('editor.fold')");
    }
    assert_eq!(page.eval("() => Array.from(window.editor.core.visibleLines())"), json!([0, 1, 3, 5]));
    assert_eq!(selections(page)[0]["head"], json!(8));
    page.press("ArrowDown");
    let line3 = "fn a() {\n    one\n    two\n".len() as i64;
    assert_eq!(selections(page)[0]["head"], json!(line3 + 1));

    let marker = page.eval(
        r#"() => {
            const e = window.editor;
            e.setSelections([{ anchor: 0, head: 0 }]);
            e.core.render(true);
            const x0 = e.core.caret_x();
            e.setSelections([{ anchor: 1, head: 1 }]);
            e.core.render(true);
            const cw = e.core.caret_x() - x0;
            return { x: x0 - 1.5 * cw, y: e.core.line_height() / 2 };
        }"#,
    );
    let b = canvas(page);
    page.mouse_click(b.x + marker["x"].f(), b.y + marker["y"].f());
    assert_eq!(page.eval("() => Array.from(window.editor.core.visibleLines())"), json!([0, 5]));
});

e2e!(word_wrap_shows_a_long_line_as_rows_and_moves_by_rows, |page| {
    let line = (0..60).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
    open(page, &format!("{line}\nnext"));
    page.eval("() => window.editor.setOptions({ wordWrap: 'on' })");
    set_cursor(page, &[0]);
    page.press("ArrowDown");
    let head = selections(page)[0]["head"].i();
    assert!(head > 0);
    assert!(head < line.len() as i64);
    let y0 = caret_point(page, 0).1;
    let y1 = caret_point(page, head).1;
    assert!(y1 > y0, "{y1} > {y0}");
    page.eval("() => window.editor.setOptions({ wordWrap: 'off' })");
    set_cursor(page, &[0]);
    page.press("ArrowDown");
    assert_eq!(selections(page)[0]["head"].i(), line.len() as i64 + 1);
});

e2e!(decorations_draw_backgrounds_gutter_bars_and_overview_marks_and_move_with_edits, |page| {
    open(page, "alpha beta gamma\nsecond line");
    let px = |x: f64, y: f64| {
        page.eval_with(
            r#"([x, y]) => {
                const e = window.editor;
                e.core.render(false);
                const dpr = window.devicePixelRatio || 1;
                const d = e.snapshot().getContext('2d').getImageData(Math.round(x * dpr), Math.round(y * dpr), 1, 1).data;
                return [d[0], d[1], d[2]];
            }"#,
            json!([x, y]),
        )
    };
    let start = 6;
    let lh = page
        .eval(
            r#"async () => {
                const { defineDecorationType } = await import('/rustaco.js');
                const type = await defineDecorationType({ background: '#ff0000', gutter: '#00ff00', overviewRuler: '#0000ff', underline: 'wavy' });
                const model = window.editor.getModel();
                window.decorationType = type;
                window.decorations = model.createDecorationsCollection([{ start: 6, end: 10, type }]);
                return window.editor.core.line_height();
            }"#,
        )
        .f();
    let beta = caret_point(page, start + 1);
    assert_eq!(px(beta.0, beta.1 - lh / 2.0 + 3.0), json!([255, 0, 0]));
    assert_eq!(px(3.0, lh / 2.0), json!([0, 255, 0]));
    // The mark sits under the scrollbar thumb at the top; look for it down the strip below.
    let blue_rows = page
        .eval(
            r#"() => {
                const e = window.editor;
                e.setValue(e.getValue() + '\n'.repeat(300) + 'end');
                window.decorations.set([{ start: e.getValue().length - 3, end: e.getValue().length, type: window.decorationType }]);
                e.core.render(false);
                const dpr = window.devicePixelRatio || 1;
                const x = Math.round((e.canvas.clientWidth - 5) * dpr);
                const d = e.snapshot().getContext('2d').getImageData(x, 0, 1, e.canvas.height).data;
                let n = 0;
                for (let i = 0; i < d.length; i += 4) if (d[i] === 0 && d[i + 1] === 0 && d[i + 2] === 255) n++;
                window.decorations.set([{ start: 6, end: 10, type: window.decorationType }]);
                return n;
            }"#,
        )
        .i();
    assert!(blue_rows > 0, "{blue_rows}");
    // Typing before the decoration moves it along.
    set_cursor(page, &[0]);
    page.type_text("xx");
    let moved = caret_point(page, start + 3);
    assert_eq!(px(moved.0, moved.1 - lh / 2.0 + 3.0), json!([255, 0, 0]));
    page.eval("() => window.decorations.clear()");
    assert_ne!(px(3.0, lh / 2.0), json!([0, 255, 0]));
});

e2e!(the_minimap_shows_the_document_and_scrolls_it_on_click_and_drag, |page| {
    let text: Vec<String> = (0..2000).map(|i| format!("let value{i} = {i};")).collect();
    open(page, &text.join("\n"));
    page.eval("() => window.editor.setOptions({ minimap: { enabled: true } })");
    let b = canvas(page);
    // A click low on the minimap scrolls down.
    page.mouse_click(b.x + b.width - 40.0, b.y + b.height - 10.0);
    let after_click = page.eval("() => window.editor.getScrollTop()").f();
    assert!(after_click > 1000.0, "{after_click}");
    // Dragging the slider up scrolls back.
    let before = page.eval("() => window.editor.getScrollTop()").f();
    page.mouse_move(b.x + b.width - 40.0, b.y + b.height - 10.0);
    page.mouse_down();
    page.mouse_move_steps(b.x + b.width - 40.0, b.y + 5.0, 5);
    page.mouse_up();
    let after_drag = page.eval("() => window.editor.getScrollTop()").f();
    assert!(after_drag < before, "{after_drag} < {before}");
    page.eval("() => window.editor.setOptions({ minimap: { enabled: false } })");
});

e2e!(sticky_scroll_pins_the_enclosing_headers_a_click_on_one_goes_there, |page| {
    let body = (0..80).map(|i| format!("        step{i}();")).collect::<Vec<_>>().join("\n");
    open(page, &format!("impl Thing {{\n    fn run() {{\n{body}\n    }}\n}}"));
    page.eval(
        r#"() => {
            const e = window.editor;
            e.refreshFolding();
            e.setOptions({ stickyScroll: { enabled: true } });
            e.setScrollTop(40 * e.core.line_height());
            e.core.render(false);
        }"#,
    );
    let b = canvas(page);
    let lh = page.eval("() => window.editor.core.line_height()").f();
    // The second pinned row is `fn run() {` on line 1.
    page.mouse_click(b.x + 200.0, b.y + lh * 1.5);
    assert_eq!(selections(page)[0]["head"].i(), "impl Thing {\n    ".len() as i64);
    assert_eq!(page.eval("() => window.editor.getScrollTop()"), json!(0));
});

e2e!(view_zones_open_space_between_lines_content_widgets_follow_their_position, |page| {
    open(page, "one\ntwo\nthree");
    let info = page.eval(
        r#"() => {
            const e = window.editor;
            const lh = e.core.line_height();
            const zone = document.createElement('div');
            zone.textContent = 'zone';
            e.addViewZone({ afterLine: 0, height: 40, domNode: zone });
            const widget = { domNode: document.createElement('div'), position: 5, preference: 'below' };
            widget.domNode.textContent = 'hover';
            e.addContentWidget(widget);
            e.setSelections([{ anchor: 4, head: 4 }]);
            e.core.render(false);
            window.zoneNode = zone;
            window.widget = widget;
            return { lh, lineTwoY: e.core.caret_y() };
        }"#,
    );
    let lh = info["lh"].f();
    assert_eq!(info["lineTwoY"].f(), lh + 40.0);
    page.wait_for_function("() => window.zoneNode.style.display !== 'none' && window.widget.domNode.style.top !== ''");
    let placed = page.eval(
        r#"() => ({
            zoneTop: parseFloat(window.zoneNode.style.top),
            widgetTop: parseFloat(window.widget.domNode.style.top),
        })"#,
    );
    assert_eq!(placed["zoneTop"].f(), lh);
    assert_eq!(placed["widgetTop"].f(), lh + 40.0 + lh);
});

e2e!(ime_composition_shows_inline_and_commits_once, |page| {
    open(page, "ab");
    set_cursor(page, &[1]);
    page.eval(
        r#"() => {
            const input = document.querySelector('textarea');
            const fire = (type, data) => input.dispatchEvent(new CompositionEvent(type, { data, bubbles: true }));
            fire('compositionstart', '');
            fire('compositionupdate', 'k');
            fire('compositionupdate', 'ka');
            window.during = window.editor.getValue();
            fire('compositionupdate', 'か');
            fire('compositionend', 'か');
        }"#,
    );
    assert_eq!(page.eval("() => window.during"), json!("akab"));
    assert_eq!(value(page), "aかb");
    page.press(&format!("{MOD}+z"));
    assert_eq!(value(page), "ab");
});

e2e!(the_textarea_mirrors_the_caret_line_for_screen_readers, |page| {
    open(page, "first line\nsecond line");
    set_cursor(page, &[14]);
    page.press("Shift+ArrowRight");
    // The mirror follows a moment after the caret moves.
    poll_eq(
        || {
            page.eval(
                r#"() => {
                    const t = document.querySelector('textarea');
                    return [t.value, t.selectionStart, t.selectionEnd, t.getAttribute('aria-label')];
                }"#,
            )
        },
        json!(["second line", 3, 4, "Editor content"]),
    );
    // beforeinput from a virtual keyboard deletes through the editor.
    page.eval(
        r#"() => document.querySelector('textarea').dispatchEvent(
            new InputEvent('beforeinput', { inputType: 'deleteContentBackward', cancelable: true, bubbles: true }))"#,
    );
    assert_eq!(value(page), "first line\nsecnd line");
});

e2e!(a_multi_cursor_copy_pastes_back_one_piece_per_cursor, skip firefox "Firefox drops clipboardData from synthetic clipboard events", |page| {
    open(page, "aa bb\ncc dd\nee ff");
    let result = page.eval(
        r#"() => {
            const e = window.editor;
            const input = document.querySelector('textarea');
            e.setSelections([{ anchor: 0, head: 2 }, { anchor: 6, head: 8 }]);
            const data = new DataTransfer();
            input.dispatchEvent(new ClipboardEvent('copy', { clipboardData: data, bubbles: true, cancelable: true }));
            const copied = { text: data.getData('text/plain'), html: data.getData('text/html') };
            e.setSelections([{ anchor: 5, head: 5 }, { anchor: 11, head: 11 }]);
            input.dispatchEvent(new ClipboardEvent('paste', { clipboardData: data, bubbles: true, cancelable: true }));
            return { ...copied, value: e.getValue() };
        }"#,
    );
    assert_eq!(result["text"], json!("aa\ncc"));
    assert!(result["html"].s().contains("<pre"), "{}", result["html"]);
    assert_eq!(result["value"], json!("aa bbaa\ncc ddcc\nee ff"));
});

e2e!(scrollbar_drag_auto_scroll_past_the_edge_and_dragging_text_to_move_it, |page| {
    let text: Vec<String> = (0..300).map(|i| format!("line {i}")).collect();
    open(page, &text.join("\n"));
    // Leave room below the editor: some browsers deliver no events outside the page.
    page.eval("() => { document.getElementById('root').style.bottom = '200px'; }");
    page.wait_for_function("() => window.editor.canvas.clientHeight < window.innerHeight - 150");
    let b = canvas(page);
    // Drag the scrollbar thumb down.
    page.mouse_move(b.x + b.width - 5.0, b.y + 5.0);
    page.mouse_down();
    page.mouse_move_steps(b.x + b.width - 5.0, b.y + 105.0, 4);
    page.mouse_up();
    let after_thumb = page.eval("() => window.editor.getScrollTop()").f();
    assert!(after_thumb > 500.0, "{after_thumb}");
    // Selecting past the bottom edge keeps scrolling.
    page.eval("() => window.editor.setScrollTop(0)");
    page.mouse_move(b.x + 100.0, b.y + 10.0);
    page.mouse_down();
    page.mouse_move_steps(b.x + 100.0, b.y + b.height + 60.0, 3);
    page.wait_for_timeout(300);
    page.mouse_up();
    let after_drag = page.eval("() => window.editor.getScrollTop()").f();
    assert!(after_drag > 100.0, "{after_drag}");

    // Drag "line 1" (selected) to the start of line 3.
    open(page, "line 0\nline 1\nline 2\nline 3");
    page.eval("() => window.editor.setSelections([{ anchor: 7, head: 13 }])");
    let from = caret_point(page, 9);
    page.eval("() => window.editor.setSelections([{ anchor: 7, head: 13 }])");
    let to = caret_point(page, 21);
    page.eval("() => window.editor.setSelections([{ anchor: 7, head: 13 }])");
    page.mouse_move(b.x + from.0, b.y + from.1);
    page.mouse_down();
    page.mouse_move_steps(b.x + to.0, b.y + to.1, 5);
    page.mouse_up();
    assert_eq!(value(page), "line 0\n\nline 2\nline 1line 3");
});

e2e!(a_right_click_keeps_the_selection_and_puts_the_textarea_under_the_pointer, |page| {
    open(page, "alpha beta gamma");
    page.eval("() => window.editor.setSelections([{ anchor: 6, head: 10 }])");
    let p = caret_point(page, 8);
    page.eval("() => window.editor.setSelections([{ anchor: 6, head: 10 }])");
    let b = canvas(page);
    page.mouse_right_click(b.x + p.0, b.y + p.1);
    assert_eq!(selections(page), json!([sel(6, 10)]));
    let textarea = page.eval(
        r#"() => {
            const t = document.querySelector('textarea');
            return { events: t.style.pointerEvents, selected: t.value.slice(t.selectionStart, t.selectionEnd) };
        }"#,
    );
    assert_eq!(textarea["selected"], json!("beta"));
    page.press("Escape");
});

e2e!(the_find_widget_searches_counts_steps_and_replaces, |page| {
    open(page, "foo bar foo baz foo");
    page.press(&format!("{MOD}+f"));
    let widget = page.locator(r#"[role="dialog"][aria-label="Find"]"#);
    widget.expect_visible();
    page.type_text("foo");
    let count = widget.locator("[data-count]");
    count.expect_text("1 of 3");
    page.press("Enter");
    count.expect_text("2 of 3");
    assert_eq!(selections(page)[0], sel(8, 11));
    page.press("Shift+Enter");
    count.expect_text("1 of 3");
    page.press("Alt+r");
    page.locator(r#"[data-field="find"]"#).fill("ba.");
    count.expect_text("1 of 2");
    page.press("Escape");
    widget.expect_hidden();
    // Ctrl+H opens the replace row.
    page.press(if MOD == "Meta" { "Meta+Alt+f" } else { "Control+h" });
    page.locator(r#"[data-field="find"]"#).fill("foo");
    page.locator(r#"[data-field="replace"]"#).fill("X");
    page.locator(r#"[data-action="replaceAll"]"#).click();
    assert_eq!(value(page), "X bar X baz X");
    count.expect_text("No results");
});

e2e!(set_options_changes_the_font_cells_are_measured_again_and_clicks_land_on_the_right_char, |page| {
    open(page, "abcdefghij\nsecond line\nthird line\n");
    let before = page.eval("() => ({ cw: window.editor.core.charWidth(), lh: window.editor.core.line_height() })");
    page.eval(r#"() => window.editor.setOptions({ fontFamily: '"Courier New", monospace', fontSize: 24 })"#);
    poll_eq(|| page.eval("() => window.editor.core.line_height()"), json!(36));
    let after = page.eval("() => window.editor.core.charWidth()").f();
    assert!(after > before["cw"].f(), "{after} > {}", before["cw"]);
    // A click in the middle of the sixth cell of line 2 puts the caret after five chars.
    let b = canvas(page);
    let gutter = page
        .eval("() => { window.editor.setSelections([{ anchor: 0, head: 0 }]); window.editor.core.render(false); return window.editor.core.caret_x(); }")
        .f();
    // 5.4 cells, not 5.5: the exact middle of a cell is a tie that rounds differently with the
    // browsers' integer pointer coordinates (Chromium truncates, Firefox rounds).
    page.mouse_click(b.x + gutter + after * 5.4, b.y + 36.0 * 1.5);
    assert_eq!(selections(page), json!([sel(16, 16)]));
});
