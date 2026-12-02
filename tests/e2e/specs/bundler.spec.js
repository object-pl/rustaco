// The npm package inside a production build of Vite and of webpack 5. A bundler follows
// only literal `import()` and `new URL(literal, import.meta.url)`, so this checks that the
// language modules and their .wasm files end up in dist/ and that the page loads them
// without a 404.
//
// The package is the tarball `scripts/pack-web.sh` writes to target/npm/ (built here when it
// is missing, or taken from RUSTACO_TARBALL). It is unpacked into the test app's
// node_modules, which is what `npm install` of that tarball produces.
import { test, expect } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';

const repo = fileURLToPath(new URL('../../../', import.meta.url));
const e2e = join(repo, 'tests/e2e');
// One directory per worker process: a worker that skips these tests still runs afterAll.
const work = join(e2e, '.bundler-apps', String(process.pid));
const version = JSON.parse(readFileSync(join(repo, 'web/package.json'), 'utf8')).version;
const types = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.wasm': 'application/wasm', '.css': 'text/css', '.ico': 'image/x-icon' };

const rust = 'fn main() {\n    // note\n    let answer = 42;\n}\n';
// WGSL is a pack of its own; the second editor makes the app load two packs.
const wgsl = '@fragment\nfn main() -> @location(0) vec4<f32> {\n    return vec4<f32>(1.0);\n}\n';

const appMain = `
import { createEditor, onDidFailLoadLanguage } from 'rustaco';
window.failures = [];
onDidFailLoadLanguage((f) => window.failures.push(f.pack));
const a = await createEditor(document.getElementById('a'), { value: ${JSON.stringify(rust)}, language: 'rust' });
const b = await createEditor(document.getElementById('b'), { value: ${JSON.stringify(wgsl)}, language: 'wgsl' });
window.editors = { a, b };
window.done = Promise.all([a.ready, b.ready]);
`;
const appHtml = `<!doctype html>
<html><body style="margin:0">
<div id="a" style="width:600px;height:200px"></div>
<div id="b" style="width:600px;height:200px"></div>
<script type="module" src="/main.js"></script>
</body></html>
`;

function tarball() {
  const file = process.env.RUSTACO_TARBALL || join(repo, `target/npm/rustaco-${version}.tgz`);
  if (!existsSync(file)) execFileSync(join(repo, 'scripts/pack-web.sh'), { cwd: repo, stdio: 'inherit' });
  return file;
}

/** A new app directory with the package unpacked in node_modules and the two files above. */
function newApp(name, entry) {
  const dir = join(work, name);
  rmSync(dir, { recursive: true, force: true });
  const pkg = join(dir, 'node_modules/rustaco');
  mkdirSync(pkg, { recursive: true });
  execFileSync('tar', ['-xzf', tarball(), '-C', pkg, '--strip-components=1']);
  writeFileSync(join(dir, 'main.js'), appMain);
  writeFileSync(join(dir, entry.html.name), entry.html.text);
  writeFileSync(join(dir, 'package.json'), '{ "name": "app", "private": true, "type": "module" }');
  return dir;
}

function serve(root) {
  const server = createServer(async (req, res) => {
    const path = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)).replace(/^[/\\]+/, '');
    const file = join(root, path || 'index.html');
    if (!file.startsWith(root)) { res.writeHead(403).end(); return; }
    let body;
    try {
      body = await readFile(file);
    } catch {
      res.writeHead(404).end();
      return;
    }
    res.writeHead(200, { 'content-type': types[extname(file)] || 'application/octet-stream' }).end(body);
  });
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve(server)));
}

/** Opens the built app and asserts highlighting, no failed request, no warning. */
async function check(page, root) {
  const server = await serve(root);
  try {
    const failed = [];
    const warnings = [];
    page.on('response', (r) => { if (r.status() >= 400) failed.push(`${r.status()} ${r.url()}`); });
    page.on('console', (m) => { if ((m.type() === 'warning' || m.type() === 'error') && !m.text().includes('GL Driver Message')) warnings.push(m.text()); });
    page.on('pageerror', (e) => warnings.push(String(e)));
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await page.waitForFunction(() => window.done, null, { timeout: 30000 });
    const ready = await page.evaluate(() => window.done);
    expect(ready).toEqual([true, true]);
    expect(await page.evaluate(() => window.failures)).toEqual([]);
    // The language modules run in the worker: its link to each model exists.
    expect(await page.evaluate(() => [window.editors.a, window.editors.b].map((e) => !!e.getModel().syntax))).toEqual([true, true]);

    // Pixels of the canvas: highlighted text has several text colours, plain text one.
    const colours = await page.evaluate(async () => {
      const out = {};
      for (const [name, e] of Object.entries(window.editors)) {
        e.schedule();
        await new Promise((r) => setTimeout(r, 1500));
        await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
        const c = e.snapshot();
        const { data } = c.getContext('2d').getImageData(0, 0, c.width, c.height);
        const seen = new Set();
        for (let i = 0; i < data.length; i += 4) {
          // Bright, saturated-enough pixels only: the background and the line band are dark.
          if (data[i] + data[i + 1] + data[i + 2] < 360) continue;
          seen.add(`${data[i] >> 5},${data[i + 1] >> 5},${data[i + 2] >> 5}`);
        }
        out[name] = seen.size;
      }
      return out;
    });
    expect(colours.a, 'rust text has more than one colour').toBeGreaterThan(2);
    expect(colours.b, 'wgsl text has more than one colour').toBeGreaterThan(2);

    expect(failed).toEqual([]);
    expect(warnings).toEqual([]);
  } finally {
    server.close();
  }
}

test.describe('bundlers', () => {
  test.skip(({ browserName }) => browserName !== 'chromium', 'the build is the same for every browser');
  test.describe.configure({ mode: 'serial' });
  test.setTimeout(10 * 60 * 1000);
  test.afterAll(() => rmSync(work, { recursive: true, force: true }));

  test('Vite production build emits the packs and the page highlights', async ({ page }) => {
    const { build } = await import('vite');
    const dir = newApp('vite', { html: { name: 'index.html', text: appHtml } });
    await build({
      root: dir,
      configFile: false,
      logLevel: 'warn',
      build: { outDir: 'dist', assetsInlineLimit: 0 },
    });
    const assets = readdirSync(join(dir, 'dist/assets'));
    expect(assets.filter((f) => f.endsWith('.wasm')).length, assets.join(' ')).toBeGreaterThanOrEqual(3);
    await check(page, join(dir, 'dist'));
  });

  test('webpack 5 build emits the packs and the page highlights', async ({ page }) => {
    const { default: webpack } = await import('webpack');
    const dir = newApp('webpack', { html: { name: 'index.html', text: appHtml.replace('type="module" src="/main.js"', 'src="/main.js"') } });
    const stats = await new Promise((resolve, reject) => webpack({
      context: dir,
      mode: 'production',
      entry: './main.js',
      target: 'web',
      experiments: { topLevelAwait: true },
      output: { path: join(dir, 'dist'), publicPath: '/', filename: 'main.js', chunkFilename: '[name].[contenthash].js', assetModuleFilename: '[name].[contenthash][ext]' },
      module: { rules: [{ test: /\.wasm$/, type: 'asset/resource' }] },
    }, (err, s) => (err ? reject(err) : resolve(s))));
    expect(stats.hasErrors(), stats.toString({ all: false, errors: true })).toBe(false);
    writeFileSync(join(dir, 'dist/index.html'), readFileSync(join(dir, 'index.html')));
    const files = readdirSync(join(dir, 'dist'));
    expect(files.filter((f) => f.endsWith('.wasm')).length, files.join(' ')).toBeGreaterThanOrEqual(3);
    await check(page, join(dir, 'dist'));
  });
});
