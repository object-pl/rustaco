<p align="center"><img src="https://raw.githubusercontent.com/object-pl/rustaco/main/docs/logo.png" alt="Rustaco logo: a smiling taco" width="240"></p>

# Rustaco

A code editor component written in Rust, MIT-licensed. It runs in the browser (WASM) and in native applications on one shared text core. Its feature scope matches Monaco: multiple cursors, syntax highlighting, LSP.

Status: 1.1. `rustaco-core`, `rustaco-view`, `rustaco-syntax` and `rustaco-lsp` follow semver from 1.0.0 and so does the npm package `rustaco`; `rustaco-desktop` stays 0.x while the native frontend is on hold. The browser editor draws with WebGL2 (2D canvas as fallback) and works: highlighting for 22 languages (19 through tree-sitter, among them WGSL and the Phenome Language, 3 through TextMate grammars), multiple cursors, read-only mode (`readOnly`), markers from JS (`setModelMarkers`, `web/markers.html`), folding, word wrap, minimap, sticky scroll, find and replace, decorations, IME input, a screen reader mirror, parsing and search in a Web Worker, snippets, and language features from JS providers (completion, hover, parameter hints, go to definition, references, rename, formatting, code actions, code lens, semantic tokens, inlay hints; `web/providers.html` shows a toy language built only from them). An LSP client in Rust (`rustaco-lsp`) works over stdio on the desktop and inside the editor's wasm in the browser (`web/lsp.js` carries it over a WebSocket); a diff editor works side by side and inline (`web/diff.html`); a native frontend draws the same frames in a winit window (`cargo run -p rustaco-desktop --example editor --release -- <file>`); the plan is in ROADMAP.md.

In a web page, from npm (`npm install rustaco`) or after `./scripts/pack-web.sh` (the package lands in `target/npm/`):

```js
import { createEditor, setTheme } from 'rustaco';

await setTheme('dark');
const editor = await createEditor(document.getElementById('editor'), {
  value: 'fn main() {}\n',
  language: 'rust',
  wordWrap: 'on',
  minimap: { enabled: true },
});
editor.onDidChangeContent(() => console.log(editor.getValue()));
```

The editor module is about 370 KB gzipped; each language module (235 to 630 KB) loads the first time a model uses that language and runs as a language server in a worker: highlighting, folding, outline, and completion, definition, references and rename within the file for every bundled grammar. The page needs `'wasm-unsafe-eval'` in `script-src` when it sets a Content Security Policy; inline scripts and styles are not needed. The API is what `web/rustaco.d.ts`, `web/lsp.d.ts` and `web/diff.d.ts` declare; anything else the files export or expose is internal.

```
cargo test
```

The crate layout is in [ARCHITECTURE.md](ARCHITECTURE.md), the plan in [ROADMAP.md](ROADMAP.md). Guides: [embedding in a web page](docs/embedding-web.md), [embedding in a native application](docs/embedding-desktop.md), [adding a language](docs/adding-a-language.md); testing in [docs/testing.md](docs/testing.md); measurements in [docs/performance.md](docs/performance.md); the frozen 1.0 API and the decisions behind it in [docs/api-review.md](docs/api-review.md).

Browser demo (requires `wasm-bindgen-cli` 0.2.130, the `wasm32-unknown-unknown` target and clang; on Windows a portable LLVM unpacked into `~/tools` is found automatically):

```
./scripts/build-web.sh
cd web && python -m http.server 8765
```

Checks (the same script CI runs; `--e2e` adds the browser tests in Chromium and Firefox, written in Rust, see [docs/testing.md](docs/testing.md)):

```
./scripts/ci.sh
./scripts/ci.sh --e2e
./scripts/e2e.sh              # the browser tests alone
./scripts/e2e-bundlers.sh     # Vite and webpack builds of the npm package: the only check that needs Node
cargo bench -p rustaco-view
cd fuzz && cargo +nightly fuzz run document_ops
```

On Windows the fuzzer needs `clang_rt.asan_dynamic-x86_64.dll` from Visual Studio (`VC/Tools/MSVC/<version>/bin/Hostx64/x64`) on `PATH`.
