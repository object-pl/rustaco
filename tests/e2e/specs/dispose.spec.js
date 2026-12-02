import { test, expect } from '@playwright/test';

// `dispose()` must leave nothing behind that touches the freed editor later: before the fix
// a pending hover, fold, code lens or pack load, the resize observer and the frame all threw
// "null pointer passed to rust" after the editor was gone.

/** Page errors and console errors, for `expect(errors).toEqual([])`. */
function watch(page) {
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e.message ?? e)));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  return errors;
}

async function open(page) {
  await page.goto('/');
  await page.waitForFunction(() => window.editor?.ready);
  await page.evaluate(() => {
    const box = document.createElement('div');
    box.id = 'box';
    box.style.cssText = 'position:fixed;left:0;top:0;width:400px;height:300px';
    document.body.append(box);
  });
}

const settle = (page, ms = 1200) => page.evaluate((t) => new Promise((r) => setTimeout(r, t)), ms);

test('dispose during a pending hover, fold, code lens and completion drops their answers', async ({ page }) => {
  const errors = watch(page);
  await open(page);
  await page.evaluate(async () => {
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
  });
  await settle(page);
  expect(errors).toEqual([]);
  // Nothing of the editor is left in the container, and the late widgets never appeared.
  expect(await page.evaluate(() => document.getElementById('box').childElementCount)).toBe(0);
  expect(await page.evaluate(() => window.disposed.disposed)).toBe(true);
});

test('dispose during a hover timer and a flash message leaves no timer running', async ({ page }) => {
  const errors = watch(page);
  await open(page);
  await page.evaluate(async () => {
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
  });
  await settle(page, 2500);
  expect(errors).toEqual([]);
});

test('a language module that finishes loading after dispose is ignored', async ({ page }) => {
  const errors = watch(page);
  // The module arrives after one second; the editor is gone by then.
  await page.route('**/syntax-python/**', async (route) => {
    await new Promise((r) => setTimeout(r, 1000));
    await route.continue();
  });
  await open(page);
  const state = await page.evaluate(async () => {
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
  });
  expect(state.pending).toBe(false);
  expect(state.loading).toBe(false);
  expect(state.ownDisposed).toBe(true);
  await settle(page);
  expect(errors).toEqual([]);
});

test('a second editor in the same container survives the resize that hit the first one', async ({ page }) => {
  const errors = watch(page);
  await open(page);
  await page.evaluate(async () => {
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
  });
  await settle(page, 300);
  expect(errors).toEqual([]);
  expect(await page.evaluate(() => window.second.getValue())).toBe('second\n');
  expect(await page.evaluate(() => document.getElementById('box').querySelectorAll('canvas').length)).toBeGreaterThan(0);
  const width = await page.evaluate(() => window.second.canvas.getBoundingClientRect().width);
  expect(width).toBe(350);
});

test('dispose is idempotent and later calls do nothing', async ({ page }) => {
  const errors = watch(page);
  await open(page);
  const result = await page.evaluate(async () => {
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
  });
  expect(result.model).toBe(true);
  expect(result.again).toBe(true);
  for (const key of ['value', 'set', 'sel', 'cmd', 'find', 'opts', 'focus', 'schedule', 'snapshot', 'suggest', 'symbols', 'modelValue']) {
    expect(result[key], key).toBeUndefined();
  }
  expect(result.modelLang).toBeFalsy();
  await settle(page, 500);
  expect(errors).toEqual([]);
});

test('a model passed to the editor survives dispose and keeps working', async ({ page }) => {
  const errors = watch(page);
  await open(page);
  const result = await page.evaluate(async () => {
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
  });
  expect(result).toEqual({ value: 'still here\n', a: undefined, b: 'still here\n', afterB: 'still here\n' });
  await settle(page, 500);
  expect(errors).toEqual([]);
});

test('dispose while a mouse drag is in progress removes the window listeners and the autoscroll timer', async ({ page }) => {
  const errors = watch(page);
  await open(page);
  await page.evaluate(async () => {
    const { createEditor } = await import('/rustaco.js');
    const editor = await createEditor(document.getElementById('box'), { value: `${'line\n'.repeat(200)}` });
    const r = editor.canvas.getBoundingClientRect();
    editor.canvas.dispatchEvent(new MouseEvent('mousedown', { clientX: r.left + 20, clientY: r.top + 20, button: 0, bubbles: true }));
    // Above the top edge: the autoscroll interval starts.
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: r.left + 20, clientY: r.top - 40 }));
    editor.dispose();
    window.dispatchEvent(new MouseEvent('mousemove', { clientX: r.left + 20, clientY: r.top + 250 }));
    window.dispatchEvent(new MouseEvent('mouseup', {}));
  });
  await settle(page, 500);
  expect(errors).toEqual([]);
});

test('creating and disposing 50 editors leaves no listeners, observers, intervals or frames behind', async ({ page }) => {
  const errors = watch(page);
  // Count what is alive: listeners on window, document and the container (a listener with an
  // aborted signal is gone), resize observers, intervals and animation frames.
  await page.addInitScript(() => {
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
  });
  await open(page);
  const alive = await page.evaluate(async () => {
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
  });
  // The demo page's own editor stays: the counts after 50 rounds equal the counts before.
  expect(alive.after).toEqual(alive.before);
  expect(alive.children).toBe(0);
  await settle(page, 800);
  expect(errors).toEqual([]);
});
