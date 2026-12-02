import { test, expect } from '@playwright/test';

test('a language module that fails to load warns, is reported, and setLanguage resolves false', async ({ page }) => {
  const warnings = [];
  page.on('console', (m) => { if (m.type() === 'warning') warnings.push(m.text()); });
  await page.route('**/syntax-python/**', (route) => route.fulfill({ status: 404, body: '' }));
  await page.goto('/');
  await page.waitForFunction(() => window.editor?.ready);
  const result = await page.evaluate(async () => {
    const rustaco = await import('/rustaco.js');
    const failures = [];
    const off = rustaco.onDidFailLoadLanguage((f) => failures.push({ pack: f.pack, url: f.url, hasError: !!f.error }));
    const model = await rustaco.createModel('x = 1\n');
    const bad = await model.setLanguage('python');
    const good = await model.setLanguage('rust');
    off();
    return { bad, good, failures };
  });
  expect(result.bad).toBe(false);
  expect(result.good).toBe(true);
  expect(result.failures).toHaveLength(1);
  expect(result.failures[0].pack).toBe('python');
  expect(result.failures[0].url).toContain('syntax-python/rustaco_syntax_wasm_bg.wasm');
  expect(result.failures[0].hasError).toBe(true);
  expect(warnings.filter((w) => w.includes('"python"') && w.includes('syntax-python'))).toHaveLength(1);
});
