import { test, expect } from '@playwright/test';

const mod = process.platform === 'darwin' ? 'Meta' : 'Control';
const TEXT = 'alpha beta gamma\nsecond line\nthird line\n';

async function open(page, value = TEXT, language = 'markers-test') {
  await page.goto('/');
  await page.waitForFunction(() => window.editor?.ready);
  await page.evaluate(async ([v, l]) => {
    const e = window.editor;
    e.setValue(v);
    await e.getModel().setLanguage(l);
    e.focus();
  }, [value, language]);
}

const markers = (page, owner) => page.evaluate(async (o) => {
  const { getModelMarkers } = await import('/rustaco.js');
  return getModelMarkers(window.editor.getModel(), o);
}, owner);

const setMarkers = (page, owner, list) => page.evaluate(async ([o, l]) => {
  const { setModelMarkers, MarkerSeverity } = await import('/rustaco.js');
  const severities = { error: MarkerSeverity.Error, warning: MarkerSeverity.Warning, info: MarkerSeverity.Info, hint: MarkerSeverity.Hint };
  await setModelMarkers(window.editor.getModel(), o, l.map((m) => ({ ...m, severity: severities[m.severity] })));
}, [owner, list]);

const setCursor = (page, offset) => page.evaluate((o) => window.editor.setSelections([{ anchor: o, head: o }]), offset);
const head = (page) => page.evaluate(() => window.editor.getSelections()[0].head);
const hover = (page) => page.locator('[role="tooltip"][aria-label="Hover"]');

async function showHover(page) {
  await page.keyboard.press(`${mod}+k`);
  await page.keyboard.press(`${mod}+i`);
}

test('markers of two owners coexist; an empty list clears one owner', async ({ page }) => {
  await open(page);
  await setMarkers(page, 'lint', [{ severity: 'error', message: 'bad alpha', range: { start: 0, end: 5 }, source: 'lint', code: 'E1' }]);
  await setMarkers(page, 'style', [{ severity: 'warning', message: 'odd beta', range: { start: 6, end: 10 } }]);
  const all = await markers(page);
  expect(all.map((m) => [m.owner, m.severity, m.message, m.range.start, m.range.end])).toEqual([
    ['lint', 8, 'bad alpha', 0, 5],
    ['style', 4, 'odd beta', 6, 10],
  ]);
  expect(all[0].source).toBe('lint');
  expect(all[0].code).toBe('E1');

  // Setting one owner again replaces only its markers.
  await setMarkers(page, 'lint', [{ severity: 'info', message: 'moved', range: { start: 11, end: 16 } }]);
  expect((await markers(page)).map((m) => [m.owner, m.message])).toEqual([['style', 'odd beta'], ['lint', 'moved']]);
  await setMarkers(page, 'lint', []);
  expect((await markers(page)).map((m) => m.owner)).toEqual(['style']);
  expect(await markers(page, 'lint')).toEqual([]);
  await setMarkers(page, 'style', []);
  expect(await markers(page)).toEqual([]);
});

test('markers draw in the diagnostic style and go away when cleared', async ({ page }) => {
  await open(page);
  const gutter = () => page.evaluate(() => {
    const e = window.editor;
    e.core.render(false);
    const lh = e.core.line_height();
    const dpr = window.devicePixelRatio || 1;
    const d = e.snapshot().getContext('2d').getImageData(Math.round(3 * dpr), Math.round((lh / 2) * dpr), 1, 1).data;
    return [d[0], d[1], d[2]];
  });
  const before = await gutter();
  await setMarkers(page, 'lint', [{ severity: 'error', message: 'bad', range: { start: 0, end: 5 } }]);
  expect(await gutter()).toEqual([0xf1, 0x4c, 0x4c]);
  await setMarkers(page, 'lint', []);
  expect(await gutter()).toEqual(before);
});

test('hover shows the marker message and source, and a hover provider adds its text', async ({ page }) => {
  await open(page);
  await setMarkers(page, 'lint', [{ severity: 'error', message: 'bad alpha', range: { start: 0, end: 5 }, source: 'lint', code: 'E1' }]);
  await setCursor(page, 2);
  await showHover(page);
  await expect(hover(page)).toContainText('bad alpha');
  await expect(hover(page)).toContainText('lint(E1)');
  await page.keyboard.press('Escape');
  await expect(hover(page)).toBeHidden();

  // A provider answers for the same word: both texts show, the marker's first.
  await page.evaluate(async () => {
    const { languages } = await import('/rustaco.js');
    window.hoverProvider = languages.registerHoverProvider('markers-test', {
      provideHover: () => ({ contents: 'provider text', range: { start: 0, end: 5 } }),
    });
  });
  await setCursor(page, 3);
  await showHover(page);
  await expect(hover(page)).toContainText('bad alpha');
  await expect(hover(page)).toContainText('provider text');
  const text = await hover(page).innerText();
  expect(text.indexOf('bad alpha')).toBeLessThan(text.indexOf('provider text'));
  await page.keyboard.press('Escape');

  // Where no marker is, only the provider answers.
  await setCursor(page, 8);
  await showHover(page);
  await expect(hover(page)).toContainText('provider text');
  await expect(hover(page)).not.toContainText('bad alpha');
  await page.evaluate(() => window.hoverProvider.dispose());
});

test('overlapping markers of two owners show both messages', async ({ page }) => {
  await open(page);
  await setMarkers(page, 'a', [{ severity: 'warning', message: 'from a', range: { start: 0, end: 5 } }]);
  await setMarkers(page, 'b', [{ severity: 'error', message: 'from b', range: { start: 2, end: 8 } }]);
  await setCursor(page, 3);
  await showHover(page);
  await expect(hover(page)).toContainText('from a');
  await expect(hover(page)).toContainText('from b');
});

test('F8 and Shift+F8 step through the markers and wrap around', async ({ page }) => {
  await open(page);
  await setMarkers(page, 'a', [
    { severity: 'error', message: 'one', range: { start: 6, end: 10 } },
    { severity: 'warning', message: 'three', range: { start: 29, end: 33 } },
  ]);
  await setMarkers(page, 'b', [{ severity: 'info', message: 'two', range: { start: 17, end: 23 } }]);
  await setCursor(page, 0);
  await page.keyboard.press('F8');
  expect(await head(page)).toBe(6);
  await expect(hover(page)).toContainText('one');
  await page.keyboard.press('F8');
  expect(await head(page)).toBe(17);
  await page.keyboard.press('F8');
  expect(await head(page)).toBe(29);
  await page.keyboard.press('F8');
  expect(await head(page)).toBe(6);
  await page.keyboard.press('Shift+F8');
  expect(await head(page)).toBe(29);
  await page.keyboard.press('Shift+F8');
  expect(await head(page)).toBe(17);
});

test('markers move with edits', async ({ page }) => {
  await open(page);
  await setMarkers(page, 'lint', [{ severity: 'error', message: 'beta is wrong', range: { start: 6, end: 10 } }]);
  await setCursor(page, 0);
  await page.keyboard.type('>>> ');
  const [m] = await markers(page);
  expect([m.range.start, m.range.end]).toEqual([10, 14]);
  await setCursor(page, 12);
  await showHover(page);
  await expect(hover(page)).toContainText('beta is wrong');
});

test('ranges are clamped to the text and an empty range covers one char', async ({ page }) => {
  await open(page, 'abc');
  await setMarkers(page, 'lint', [{ severity: 'hint', message: 'past the end', range: { start: 1, end: 99 } }]);
  expect((await markers(page)).map((m) => [m.range.start, m.range.end])).toEqual([[1, 3]]);
  await setMarkers(page, 'empty', [{ severity: 'info', message: 'empty range', range: { start: 1, end: 1 } }]);
  expect((await markers(page, 'empty')).map((m) => [m.range.start, m.range.end])).toEqual([[1, 2]]);
});

test('markers show in every editor of the model', async ({ page }) => {
  await open(page);
  await page.evaluate(async () => {
    const { createEditor } = await import('/rustaco.js');
    const host = document.createElement('div');
    host.style.cssText = 'position:fixed;right:0;top:0;width:300px;height:200px';
    document.body.append(host);
    window.second = await createEditor(host, { model: window.editor.getModel() });
  });
  await setMarkers(page, 'lint', [{ severity: 'error', message: 'seen twice', range: { start: 0, end: 5 } }]);
  const gutter = (name) => page.evaluate((n) => {
    const e = window[n] ?? window.editor;
    e.core.render(false);
    const dpr = window.devicePixelRatio || 1;
    const d = e.snapshot().getContext('2d').getImageData(Math.round(3 * dpr), Math.round((e.core.line_height() / 2) * dpr), 1, 1).data;
    return [d[0], d[1], d[2]];
  }, name);
  expect(await gutter('editor')).toEqual([0xf1, 0x4c, 0x4c]);
  expect(await gutter('second')).toEqual([0xf1, 0x4c, 0x4c]);
});
