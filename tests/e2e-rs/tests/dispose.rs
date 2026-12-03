//! `dispose()` must leave nothing behind that touches the freed editor later: before the fix
//! a pending hover, fold, code lens or pack load, the resize observer and the frame all threw
//! "null pointer passed to rust" after the editor was gone (dispose.spec.js).
use rustaco_e2e::prelude::*;

fn open(page: &Page) {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    page.eval(
        r#"() => {
            const box = document.createElement('div');
            box.id = 'box';
            box.style.cssText = 'position:fixed;left:0;top:0;width:400px;height:300px';
            document.body.append(box);
        }"#,
    );
}

fn settle(page: &Page, ms: u64) {
    page.eval_with("(t) => new Promise((r) => setTimeout(r, t))", json!(ms));
}

e2e!(dispose_during_a_pending_hover_fold_code_lens_and_completion_drops_their_answers, |page| {
    open(page);
    page.eval(
        r#"async () => {
            const { createEditor, languages } = await import('/rustaco.js');
            const slow = (value) => new Promise((resolve) => setTimeout(() => resolve(value), 400));
            languages.registerHoverProvider('dispose-test', { provideHover: () => slow({ contents: 'late' }) });
            languages.registerFoldingRangeProvider('dispose-test', { provideFoldingRanges: () => slow([{ start: 0, end: 1 }]) });
            languages.registerCodeLensProvider('dispose-test', { provideCodeLenses: () => slow([{ line: 0, title: 'late lens' }]) });
            languages.registerCompletionItemProvider('dispose-test', { provideCompletionItems: () => slow([{ label: 'later' }]) });
            const editor = await createEditor(document.getElementById('box'), { value: 'one\ntwo\nthree\n', language: 'dispose-test' });
            await editor.ready;
            // Requests in flight plus the timers that start more of them.
            editor.features.showHover(1);
            editor.features.refreshCodeLens();
            editor.features.refreshSemanticTokens();
            editor.refreshFolding();
            editor.refreshFoldingSoon();
            editor.refreshFindSoon();
            editor.suggest.trigger({ explicit: true });
            editor.setSelections([{ anchor: 1, head: 1 }]);
            editor.features.mouseMove(5, 5);
            editor.dispose();
            window.disposed = editor;
        }"#,
    );
    settle(page, 1200);
    assert_eq!(page.errors(), Vec::<String>::new());
    // Nothing of the editor is left in the container, and the late widgets never appeared.
    assert_eq!(page.eval("() => document.getElementById('box').childElementCount"), json!(0));
    assert_eq!(page.eval("() => window.disposed.disposed"), json!(true));
});

e2e!(dispose_during_a_hover_timer_and_a_flash_message_leaves_no_timer_running, |page| {
    open(page);
    page.eval(
        r#"async () => {
            const { createEditor, languages } = await import('/rustaco.js');
            languages.registerHoverProvider('dispose-timer', { provideHover: () => ({ contents: 'now' }) });
            const editor = await createEditor(document.getElementById('box'), { value: 'one two\n', language: 'dispose-timer' });
            await editor.ready;
            // The pointer rests over a word: the hover timer (300 ms) is pending when the editor goes.
            const p = editor.core.positionOf(1);
            const r = editor.canvas.getBoundingClientRect();
            editor.canvas.dispatchEvent(new MouseEvent('mousemove', { clientX: r.left + p[0] + 3, clientY: r.top + p[1] + 3, bubbles: true }));
            editor.features.gotoMarker(1);
            editor.dispose();
        }"#,
    );
    settle(page, 2500);
    assert_eq!(page.errors(), Vec::<String>::new());
});

e2e!(a_language_module_that_finishes_loading_after_dispose_is_ignored, |page| {
    // The module arrives after one second; the editor is gone by then.
    page.site().delay("/syntax-python/", 1000);
    open(page);
    let state = page.eval(
        r#"async () => {
            const { createEditor, createModel } = await import('/rustaco.js');
            const own = await createEditor(document.getElementById('box'), { value: 'x = 1\n', language: 'python' });
            const ownModel = own.getModel();
            const pending = own.ready;
            own.dispose();
            // A model of the page's own, disposed while its module loads too.
            const model = await createModel('y = 2\n');
            const loading = model.setLanguage('python');
            model.dispose();
            return { pending: await Promise.race([pending, new Promise((r) => setTimeout(() => r('timeout'), 5000))]), loading: await loading, ownDisposed: ownModel.disposed };
        }"#,
    );
    assert_eq!(state["pending"], json!(false));
    assert_eq!(state["loading"], json!(false));
    assert_eq!(state["ownDisposed"], json!(true));
    settle(page, 1200);
    assert_eq!(page.errors(), Vec::<String>::new());
});

e2e!(a_second_editor_in_the_same_container_survives_the_resize_that_hit_the_first_one, |page| {
    open(page);
    page.eval(
        r#"async () => {
            const { createEditor } = await import('/rustaco.js');
            const box = document.getElementById('box');
            const first = await createEditor(box, { value: 'first\n' });
            first.dispose();
            window.second = await createEditor(box, { value: 'second\n' });
            // Resize the container twice and let the observers run.
            box.style.width = '300px';
            await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
            box.style.width = '350px';
            box.style.height = '200px';
            await new Promise((r) => setTimeout(r, 300));
        }"#,
    );
    settle(page, 300);
    assert_eq!(page.errors(), Vec::<String>::new());
    assert_eq!(page.eval("() => window.second.getValue()"), json!("second\n"));
    assert!(page.eval("() => document.getElementById('box').querySelectorAll('canvas').length").i() > 0);
    assert_eq!(page.eval("() => window.second.canvas.getBoundingClientRect().width"), json!(350));
});

e2e!(dispose_is_idempotent_and_later_calls_do_nothing, |page| {
    open(page);
    let result = page.eval(
        r#"async () => {
            const { createEditor } = await import('/rustaco.js');
            const editor = await createEditor(document.getElementById('box'), { value: 'abc\n', language: 'rust' });
            await editor.ready;
            const model = editor.getModel();
            editor.dispose();
            editor.dispose();
            const out = {};
            out.value = editor.getValue();
            out.set = editor.setValue('zzz');
            out.sel = editor.setSelections([{ anchor: 0, head: 1 }]);
            out.cmd = editor.runCommand('selectAll');
            out.find = editor.find('a');
            out.opts = editor.setOptions({ readOnly: true });
            out.focus = editor.focus();
            out.schedule = editor.schedule();
            out.snapshot = editor.snapshot();
            out.suggest = await editor.triggerSuggest();
            out.symbols = await editor.getDocumentSymbols();
            out.model = model.disposed;
            out.modelValue = model.getValue();
            out.modelLang = await model.setLanguage('rust');
            model.dispose();
            out.again = editor.getModel() === model;
            return out;
        }"#,
    );
    assert_eq!(result["model"], json!(true));
    assert_eq!(result["again"], json!(true));
    for key in [
        "value",
        "set",
        "sel",
        "cmd",
        "find",
        "opts",
        "focus",
        "schedule",
        "snapshot",
        "suggest",
        "symbols",
        "modelValue",
    ] {
        // `undefined` drops out of the JSON the page returns.
        assert!(result.get(key).is_none(), "{key} is {}", result[key]);
    }
    assert!(matches!(&result["modelLang"], Value::Null | Value::Bool(false)) || result.get("modelLang").is_none());
    settle(page, 500);
    assert_eq!(page.errors(), Vec::<String>::new());
});

e2e!(a_model_passed_to_the_editor_survives_dispose_and_keeps_working, |page| {
    open(page);
    let result = page.eval(
        r#"async () => {
            const { createEditor, createModel } = await import('/rustaco.js');
            const model = await createModel('shared\n', 'rust');
            const a = await createEditor(document.getElementById('box'), { model });
            const b = await createEditor(document.getElementById('box'), { model });
            a.dispose();
            b.setValue('still here\n');
            const out = { value: model.getValue(), a: a.getValue(), b: b.getValue() };
            b.dispose();
            out.afterB = model.getValue();
            model.dispose();
            return out;
        }"#,
    );
    // `a` is undefined after dispose, so its key is absent.
    assert_eq!(result, json!({ "value": "still here\n", "b": "still here\n", "afterB": "still here\n" }));
    settle(page, 500);
    assert_eq!(page.errors(), Vec::<String>::new());
});

e2e!(dispose_while_a_mouse_drag_is_in_progress_removes_the_window_listeners_and_the_autoscroll_timer, |page| {
    open(page);
    page.eval(
        r#"async () => {
            const { createEditor } = await import('/rustaco.js');
            const editor = await createEditor(document.getElementById('box'), { value: `${'line\n'.repeat(200)}` });
            const r = editor.canvas.getBoundingClientRect();
            editor.canvas.dispatchEvent(new MouseEvent('mousedown', { clientX: r.left + 20, clientY: r.top + 20, button: 0, bubbles: true }));
            // Above the top edge: the autoscroll interval starts.
            window.dispatchEvent(new MouseEvent('mousemove', { clientX: r.left + 20, clientY: r.top - 40 }));
            editor.dispose();
            window.dispatchEvent(new MouseEvent('mousemove', { clientX: r.left + 20, clientY: r.top + 250 }));
            window.dispatchEvent(new MouseEvent('mouseup', {}));
        }"#,
    );
    settle(page, 500);
    assert_eq!(page.errors(), Vec::<String>::new());
});

e2e!(creating_and_disposing_50_editors_leaves_no_listeners_observers_intervals_or_frames_behind, |page| {
    // Count what is alive: listeners on window, document and the container (a listener with an
    // aborted signal is gone), resize observers, intervals and animation frames.
    page.add_init_script(
        r#"() => {
            const live = new Set();
            const add = EventTarget.prototype.addEventListener;
            const remove = EventTarget.prototype.removeEventListener;
            EventTarget.prototype.addEventListener = function (type, fn, options) {
              if (this === window || this === document || this.id === 'box') live.add({ target: this, type, fn, signal: options?.signal ?? null });
              return add.call(this, type, fn, options);
            };
            EventTarget.prototype.removeEventListener = function (type, fn, options) {
              for (const l of live) if (l.target === this && l.type === type && l.fn === fn) live.delete(l);
              return remove.call(this, type, fn, options);
            };
            const observers = new Set();
            const RO = window.ResizeObserver;
            window.ResizeObserver = class extends RO {
              observe(...a) { observers.add(this); return super.observe(...a); }
              disconnect() { observers.delete(this); return super.disconnect(); }
              unobserve(...a) { return super.unobserve(...a); }
            };
            const intervals = new Set();
            const si = window.setInterval;
            const ci = window.clearInterval;
            window.setInterval = (fn, ms, ...a) => { const id = si(fn, ms, ...a); intervals.add(id); return id; };
            window.clearInterval = (id) => { intervals.delete(id); return ci(id); };
            const frames = new Set();
            const raf = window.requestAnimationFrame;
            const caf = window.cancelAnimationFrame;
            window.requestAnimationFrame = (fn) => { const id = raf((t) => { frames.delete(id); fn(t); }); frames.add(id); return id; };
            window.cancelAnimationFrame = (id) => { frames.delete(id); return caf(id); };
            window.alive = () => ({
              listeners: [...live].filter((l) => !l.signal?.aborted).length,
              observers: observers.size,
              intervals: intervals.size,
              frames: frames.size,
            });
        }"#,
    );
    open(page);
    let alive = page.eval(
        r#"async () => {
            const { createEditor } = await import('/rustaco.js');
            const box = document.getElementById('box');
            document.activeElement?.blur();
            const quiet = () => new Promise((r) => setTimeout(r, 300));
            await quiet();
            const before = window.alive();
            for (let i = 0; i < 50; i++) {
              const editor = await createEditor(box, { value: `let n = ${i};\n`, language: i % 2 ? 'rust' : '' });
              editor.focus();
              editor.canvas.dispatchEvent(new MouseEvent('mousedown', { clientX: 20, clientY: 5, button: 0, bubbles: true }));
              editor.dispose();
            }
            await quiet();
            return { before, after: window.alive(), children: box.childElementCount };
        }"#,
    );
    // The demo page's own editor stays: the counts after 50 rounds equal the counts before.
    for what in ["listeners", "observers", "intervals"] {
        assert_eq!(alive["after"][what], alive["before"][what], "{what}");
    }
    // The page's own editor may have one animation frame pending at the moment of sampling,
    // before or after; a leak would add a frame per editor, not one.
    assert!(alive["after"]["frames"].i() <= alive["before"]["frames"].i().max(1), "{alive}");
    assert_eq!(alive["children"], json!(0));
    settle(page, 800);
    assert_eq!(page.errors(), Vec::<String>::new());
});
