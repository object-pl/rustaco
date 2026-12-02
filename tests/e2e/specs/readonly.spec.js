import { test, expect } from '@playwright/test';

const mod = process.platform === 'darwin' ? 'Meta' : 'Control';
const TEXT = 'one two\nthree four\n';

async function open(page, readOnly = true, value = TEXT) {
  await page.goto('/');
  await page.waitForFunction(() => window.editor?.ready);
  await page.evaluate(async ([v, ro]) => {
    const e = window.editor;
    e.setValue(v);
    await e.getModel().setLanguage('readonly-test');
    e.setOptions({ readOnly: ro });
    e.focus();
  }, [value, readOnly]);
}

const value = (page) => page.evaluate(() => window.editor.getValue());
const selection = (page) => page.evaluate(() => window.editor.getSelections()[0]);
const setSelection = (page, anchor, head = anchor) => page.evaluate(([a, h]) => window.editor.setSelections([{ anchor: a, head: h }]), [anchor, head]);

const clipboardEvent = (page, type, text = '') => page.evaluate(([t, s]) => {
  const data = new DataTransfer();
  if (s) data.setData('text/plain', s);
  const event = new ClipboardEvent(t, { clipboardData: data, bubbles: true, cancelable: true });
  window.editor.input.dispatchEvent(event);
  return data.getData('text/plain');
}, [type, text]);

test('typing, deleting, Enter, Tab, paste, cut, undo and edit commands do nothing', async ({ page }) => {
  await open(page, false);
  // One real edit first, so undo has something to undo.
  await setSelection(page, 0);
  await page.keyboard.type('x');
  expect(await value(page)).toBe('xone two\nthree four\n');
  await page.evaluate(() => window.editor.setOptions({ readOnly: true }));

  await setSelection(page, 3);
  await page.keyboard.type('abc');
  await page.keyboard.press('Backspace');
  await page.keyboard.press('Delete');
  await page.keyboard.press('Enter');
  await page.keyboard.press('Tab');
  await page.keyboard.press(`${mod}+z`);
  await page.keyboard.press(`${mod}+Shift+z`);
  await page.keyboard.press(`${mod}+/`);
  await page.keyboard.press('Alt+ArrowDown');
  await page.keyboard.press(`${mod}+Shift+k`);
  await page.keyboard.press(`${mod}+Backspace`);
  expect(await value(page)).toBe('xone two\nthree four\n');
  expect(await selection(page)).toEqual({ anchor: 3, head: 3 });

  await clipboardEvent(page, 'paste', 'pasted');
  await setSelection(page, 0, 4);
  await clipboardEvent(page, 'cut');
  expect(await value(page)).toBe('xone two\nthree four\n');
  expect(await page.evaluate(() => window.editor.runCommand('undo'))).toBe(true);
  expect(await value(page)).toBe('xone two\nthree four\n');
  await page.evaluate(() => window.editor.insertSnippet('snippet'));
  expect(await value(page)).toBe('xone two\nthree four\n');
});

test('selection, copy, navigation, find and hover keep working', async ({ page }) => {
  await open(page);
  await page.evaluate(async () => {
    const { languages } = await import('/rustaco.js');
    window.hoverProvider = languages.registerHoverProvider('readonly-test', {
      provideHover: () => ({ contents: 'still hovering' }),
    });
  });
  await setSelection(page, 0);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowDown');
  expect((await selection(page)).head).toBe(9);
  await page.keyboard.press('Shift+End');
  expect(await selection(page)).toEqual({ anchor: 9, head: 18 });
  await page.keyboard.press(`${mod}+a`);
  expect(await selection(page)).toEqual({ anchor: 0, head: 19 });

  // Copy still works: the text the copy event writes, and the clipboard event itself.
  expect(await page.evaluate(() => window.editor.core.copy())).toBe(TEXT);
  await clipboardEvent(page, 'copy');

  expect(await page.evaluate(() => window.editor.find('o'))).toBe(3);
  expect(await page.evaluate(() => window.editor.findNext())).toBe(true);

  await setSelection(page, 2);
  await page.keyboard.press(`${mod}+k`);
  await page.keyboard.press(`${mod}+i`);
  await expect(page.locator('[role="tooltip"][aria-label="Hover"]')).toContainText('still hovering');
  await page.evaluate(() => window.hoverProvider.dispose());
});

test('setOptions switches it on and off; the textarea says aria-readonly', async ({ page }) => {
  await open(page);
  const aria = () => page.evaluate(() => window.editor.input.getAttribute('aria-readonly'));
  expect(await aria()).toBe('true');
  await setSelection(page, 0);
  await page.keyboard.type('x');
  expect(await value(page)).toBe(TEXT);
  await page.evaluate(() => window.editor.setOptions({ readOnly: false }));
  expect(await aria()).toBe('false');
  await page.keyboard.type('x');
  expect(await value(page)).toBe(`x${TEXT}`);
  await page.evaluate(() => window.editor.setOptions({ readOnly: true }));
  await page.keyboard.type('y');
  expect(await value(page)).toBe(`x${TEXT}`);
  // Programmatic changes are not the user's.
  await page.evaluate(() => window.editor.setValue('replaced'));
  expect(await value(page)).toBe('replaced');
});

test('the createEditor option and a second editor on the same model', async ({ page }) => {
  await open(page, false);
  await page.evaluate(async () => {
    const { createEditor } = await import('/rustaco.js');
    const host = document.createElement('div');
    host.style.cssText = 'position:fixed;right:0;top:0;width:300px;height:200px';
    document.body.append(host);
    window.second = await createEditor(host, { model: window.editor.getModel(), readOnly: true });
  });
  // The second editor is read-only; the first one still edits the shared model.
  await page.evaluate(() => window.second.focus());
  await setSelection(page, 0);
  await page.keyboard.type('z');
  expect(await value(page)).toBe(TEXT);
  await page.evaluate(() => window.editor.focus());
  await page.keyboard.type('z');
  expect(await value(page)).toBe(`z${TEXT}`);
});

/** Brightness of the canvas at the middle of line `line` (0-based, no scrolling), far right of the text. */
async function lineShade(page, line) {
  return page.evaluate((n) => {
    const e = window.editor;
    e.setSelections([{ anchor: 0, head: 0 }]);
    e.core.render(false);
    const h = e.core.line_height();
    const y = e.core.caret_y() + h * (n + 0.5);
    const dpr = window.devicePixelRatio || 1;
    const d = e.snapshot().getContext('2d').getImageData(Math.round(300 * dpr), Math.round(y * dpr), 1, 1).data;
    return d[0] + d[1] + d[2];
  }, line);
}

test('renderLineHighlight: none leaves the caret line unfilled, also read-only', async ({ page }) => {
  await open(page, true, 'one\ntwo\nthree\n');
  const filled = (await lineShade(page, 0)) !== (await lineShade(page, 1));
  expect(filled, 'default: the caret line is filled').toBe(true);
  await page.evaluate(() => window.editor.setOptions({ renderLineHighlight: 'none' }));
  expect(await lineShade(page, 0)).toBe(await lineShade(page, 1));
  await page.evaluate(() => window.editor.setOptions({ renderLineHighlight: 'line' }));
  expect(await lineShade(page, 0)).not.toBe(await lineShade(page, 1));
});
