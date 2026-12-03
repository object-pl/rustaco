// Needs Node because it tests npm bundlers: this is the only Node code of the test suite.
//
// Builds a tiny app with Vite 7 and with webpack 5 from the packed npm package, and writes
// the two production builds to <out>/vite/dist and <out>/webpack/dist. A bundler follows
// only literal `import()` and `new URL(literal, import.meta.url)`, so each build has to
// contain the language modules and their .wasm files; this script checks that. Opening the
// built apps in a browser is done by `tests/e2e-rs/tests/bundler.rs` (see
// scripts/e2e-bundlers.sh), which serves the dist directories.
//
// The package is the tarball `scripts/pack-web.sh` writes to target/npm/ (built when it is
// missing, or taken from RUSTACO_TARBALL). It is unpacked into the app's node_modules, which
// is what `npm install` of that tarball produces.
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const repo = fileURLToPath(new URL('../../', import.meta.url));
const out = resolve(process.argv[2] ?? join(repo, 'target/e2e-bundled'));
const version = JSON.parse(readFileSync(join(repo, 'web/package.json'), 'utf8')).version;

// The strings of the app are what tests/e2e-rs/tests/bundler.rs expects on the page: window.done,
// window.failures and window.editors.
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

/** A new app directory with the package unpacked in node_modules and the app's files. */
function newApp(name, html) {
  const dir = join(out, name);
  rmSync(dir, { recursive: true, force: true });
  const pkg = join(dir, 'node_modules/rustaco');
  mkdirSync(pkg, { recursive: true });
  execFileSync('tar', ['-xzf', tarball(), '-C', pkg, '--strip-components=1']);
  writeFileSync(join(dir, 'main.js'), appMain);
  writeFileSync(join(dir, 'index.html'), html);
  writeFileSync(join(dir, 'package.json'), '{ "name": "app", "private": true, "type": "module" }');
  return dir;
}

function expectPacks(files, what) {
  const wasm = files.filter((f) => f.endsWith('.wasm')).length;
  if (wasm < 3) throw new Error(`${what}: ${wasm} .wasm files in the build, expected at least 3 (${files.join(' ')})`);
  console.log(`${what}: ${wasm} .wasm files`);
}

async function vite() {
  const { build } = await import('vite');
  const dir = newApp('vite', appHtml);
  await build({ root: dir, configFile: false, logLevel: 'warn', build: { outDir: 'dist', assetsInlineLimit: 0 } });
  expectPacks(readdirSync(join(dir, 'dist/assets')), 'Vite production build');
}

async function webpack() {
  const { default: webpack } = await import('webpack');
  const dir = newApp('webpack', appHtml.replace('type="module" src="/main.js"', 'src="/main.js"'));
  const stats = await new Promise((done, fail) => webpack({
    context: dir,
    mode: 'production',
    entry: './main.js',
    target: 'web',
    experiments: { topLevelAwait: true },
    output: { path: join(dir, 'dist'), publicPath: '/', filename: 'main.js', chunkFilename: '[name].[contenthash].js', assetModuleFilename: '[name].[contenthash][ext]' },
    module: { rules: [{ test: /\.wasm$/, type: 'asset/resource' }] },
  }, (err, s) => (err ? fail(err) : done(s))));
  if (stats.hasErrors()) throw new Error(stats.toString({ all: false, errors: true }));
  writeFileSync(join(dir, 'dist/index.html'), readFileSync(join(dir, 'index.html')));
  expectPacks(readdirSync(join(dir, 'dist')), 'webpack 5 build');
}

await vite();
await webpack();
console.log(`builds in ${out}`);
