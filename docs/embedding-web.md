# Embedding the editor in a web page

The package is plain ES modules plus WASM files: `rustaco.js` (the API), `rustaco-worker.js` (parsing and search off the main thread), `languages.js`, `suggest.js`, `features.js`, `lsp.js`, `diff.js`, and `pkg/` with the editor module and one module per language pack. Types are in `rustaco.d.ts` and `lsp.d.ts`. `scripts/pack-web.sh` builds the npm package into `target/npm/`.

## An editor

```js
import { createEditor, setTheme } from 'rustaco';

await setTheme('dark'); // 'light', 'high-contrast', or a VS Code theme object
const editor = await createEditor(document.getElementById('editor'), {
  value: 'fn main() {}\n',
  language: 'rust',
  wordWrap: 'on',
  minimap: { enabled: true },
  stickyScroll: { enabled: true },
});
editor.onDidChangeContent(() => save(editor.getValue()));
```

The container needs a size; the editor fills it and follows its resizes. Positions in the API are char offsets (Unicode scalar values) from the start of the text; `model.positionAt(offset)` and `model.offsetAt({ line, column })` convert to 0-based lines and columns.

Several editors can show one model (a split view): create the model with `createModel(text, language)` and pass it as `model` to each editor. Every editor keeps its own cursors, scroll position and folds.

## Options

`setOptions` takes Monaco's names: `fontFamily` and `fontSize` (the text is measured again once the font has loaded; only monospace fonts line up, since text sits on a grid of equal cells), `rulers`, `renderWhitespace` (`'none'` or `'all'`), `guides`, `occurrencesHighlight`, `bracketPairColorization`, `wordWrap`, `minimap`, `stickyScroll`, `quickSuggestions`, `maxPasteLength`, `renderLineHighlight` (`'line'`, the default, fills the line with the caret; `'none'` does not, which suits a viewer), `readOnly` (see below). `setKeymap('jetbrains')` switches the preset; `addKeybindings([{ key: 'ctrl+k ctrl+c', command: 'editor.action.commentLine', when: 'editorHasSelection' }])` adds or removes bindings (a command starting with `-` removes). `docs/keybindings.md` lists the default bindings and their status.

### Read-only mode

`setOptions({ readOnly: true })`, or `readOnly: true` in the options of `createEditor`, stops the user's edits in that editor: typing, deleting, Enter, Tab, paste, cut, undo, redo, the edit commands (comment, indent, move or delete lines, case change, snippets), accepting a completion, rename and format. Selection, copy, find, navigation, folding and providers such as hover work as before. The textarea gets `aria-readonly="true"`. It is a property of the editor, not of the model: a second editor on the same model keeps editing. `setValue` and the LSP client's workspace edits still change the text, since they are the host's changes.

## Removing an editor

`editor.dispose()` removes the editor's DOM and cancels what it started: its animation frame, timers, resize observer, the listeners on its canvas, textarea and `window`, and the hover, completion and code lens requests still waiting. A language module that finishes loading afterwards is ignored. The editor frees the model it made from `value`; a model from `createModel` is freed with `model.dispose()`, after the editors that show it. Both calls can be repeated; every other method of a disposed editor or model does nothing. A new editor can be created in the same container right after.

## Markers

`setModelMarkers(model, owner, markers)` is Monaco's `editor.setModelMarkers` with char offsets:

```js
import { setModelMarkers, MarkerSeverity } from 'rustaco';
setModelMarkers(model, 'lint', [
  { severity: MarkerSeverity.Error, message: 'Use let or const.', range: { start: 52, end: 55 }, source: 'lint', code: 'no-var' },
]);
```

A marker has `severity` (`MarkerSeverity.Error` 8, `Warning` 4, `Info` 2, `Hint` 1, as in Monaco), `message`, `range` and optionally `source` and `code`. `model.offsetAt({ line, column })` converts a line and column. Each owner's list replaces that owner's earlier one, and an empty list removes it; owners do not affect each other. Markers draw in the style the LSP client's diagnostics use (wavy red for errors, wavy yellow for warnings, dotted blue for info, dotted grey for hints, a gutter bar and a scrollbar mark for errors), in every editor of the model. Hovering a squiggle shows `message` followed by `source(code)`; if a hover provider answers at the same place, its text follows in the same card. F8 and Shift+F8 (`editor.action.marker.next` and `.prev`) move the caret through all markers of the model and wrap around at the ends. Markers move with edits, and the host sets them again after it re-checks the text. `getModelMarkers(model, owner?)` lists them with their current ranges.

The LSP client's diagnostics are markers of the owner `lsp:<languageId>`, so they have the same hover and navigation. `web/markers.html` is a runnable example: a checker with two owners, a hover provider and a read-only switch.

## Languages, the worker and CSP

A language module downloads the first time a model uses one of its languages; `detectLanguage(fileName, firstLine)` picks an id. Parsing, highlighting, bracket and fold queries, search re-runs and diffs run in a Web Worker started on first use. Where workers cannot start (a CSP without `worker-src` for the page's origin, or `setWorkersEnabled(false)` before creating models), the same work runs on the main thread in 4 ms slices per frame.

In the worker each language module is a language server. Besides highlighting it answers completion (the grammar's keywords and the file's names), definition, references and rename within the file, and the editor registers those as providers for the module's languages; `setLanguageServicesEnabled(false)` before opening a language keeps them out. Providers the page registers for the same language are asked too, and their completion items are merged with these. WGSL (`wgsl`) and the Phenome Language (`phl`, `.phsim`, `.phd`, `.phproj`) have packs of their own, with the same services. Mermaid (`mermaid`, `.mmd`) has its own small module with colours and completion of diagram types, directions, shapes and node ids.

Under a Content Security Policy the page needs `'wasm-unsafe-eval'` in `script-src`. The editor uses no inline scripts and sets styles only through the CSSOM, so `style-src 'self'` is enough. The editor also works inside Shadow DOM.

### Bundlers and failed loads

The language modules are listed in `pkg/packs.js`, which `scripts/build-web.sh` generates from the packs it builds: one literal `import('./syntax-<id>/rustaco_syntax_wasm.js')` and one literal `new URL('./syntax-<id>/rustaco_syntax_wasm_bg.wasm', import.meta.url)` per pack. Vite, Rollup and webpack 5 follow literals only, so with this list a production build emits every module and `.wasm` file as an asset, and each is still downloaded on first use. Up to 1.1.0 the path was a template string and a bundled page got a 404 for the module and no highlighting. The worker gets the modules' URLs from the page in its first message (`pkg/packs.js` has them as literals too), so it contains no dynamic import and Vite's default IIFE worker format works. `scripts/e2e-bundlers.sh` builds a small app with Vite and with webpack from the packed tarball (`tests/e2e-bundlers/build.mjs`) and opens it in Chromium (`tests/e2e-rs/tests/bundler.rs`).

A module that cannot be loaded (404, CSP, network, a pack missing from the build) logs `console.warn` with the module id and the `.wasm` URL, calls the listeners of `onDidFailLoadLanguage(fn)` once with `{ pack, url, error }`, and makes the `setLanguage` that needed it resolve to `false` (`editor.ready` too, for the initial language). The text stays editable and unhighlighted.

## Language features from providers

Providers are registered per language id with Monaco's function names and receive the model and char offsets:

```js
import { languages } from 'rustaco';

languages.registerCompletionItemProvider('mylang', {
  triggerCharacters: ['.'],
  provideCompletionItems: (model, offset) => [
    { label: 'print', kind: languages.CompletionItemKind.Function, insertText: 'print(${1:value})', isSnippet: true },
  ],
});
languages.registerHoverProvider('mylang', {
  provideHover: (model, offset) => ({ contents: ['**print** writes a value'] }),
});
```

Each registration returns `{ dispose() }`. The full list (hover, signature help, definition, references, rename, formatting, code actions, highlights, folding and selection ranges, symbols, code lens, semantic tokens, inlay hints) and each provider's shape are documented at the top of `languages.js` and typed in `rustaco.d.ts`. `web/demo-language.js` implements all of them for a toy language; `web/providers.html` shows it running. Documentation text from providers renders code blocks, inline code, bold and italic, always as text: provider HTML is never parsed.

Without providers the editor still completes words of the file, builds the outline from the syntax tree, and folds by brackets or indentation.

## A language server over WebSocket

```js
import { connectLanguageServer, webSocketTransport } from 'rustaco/lsp';

const lsp = await connectLanguageServer({
  transport: webSocketTransport('wss://example.test/lsp'),
  languageId: 'rust',
  rootUri: 'file:///project',
  onApplyEdit: (uri, edits) => openAndApply(uri, edits), // edits for files not open here
});
lsp.attach(editor.getModel(), 'file:///project/src/main.rs');
```

The transport carries one JSON-RPC message per WebSocket text frame, which is what common stdio-to-WebSocket bridges produce. Any object with `send(string)` and `onMessage(listener)` works as a transport. The client registers providers for the capabilities the server announces, keeps attached models in sync with incremental changes, and shows diagnostics as squiggles with their messages in the hover.

## Decorations and widgets

```js
const error = await defineDecorationType({ underline: 'wavy', underlineColor: '#f14c4c', overviewRuler: '#f14c4c' });
const marks = editor.getModel().createDecorationsCollection([{ start: 10, end: 14, type: error }]);
```

Decorations move with edits and show in every editor of the model. View zones (`addViewZone({ afterLine, height, domNode })`) open space between lines for DOM content; content widgets (`addContentWidget({ domNode, position })`) follow a char offset; overlay widgets sit at a fixed corner.

## Diff editor

```js
import { createDiffEditor } from 'rustaco/diff';

const diff = await createDiffEditor(container, { original: oldText, modified: newText, language: 'rust', inline: false });
diff.goToChange(true);
diff.revertChange(0);
diff.collapseUnchanged(3);
```

Both sides stay editable and the diff recomputes 200 ms after an edit. `diff.changes` lists line ranges on both sides with the char ranges that differ inside them.

## Size and limits

The editor module is about 370 KB gzipped; language modules are 235 to 630 KB each. Pastes longer than `maxPasteLength` (50,000,000 UTF-16 units by default) are refused and reported through `editor.onDidRefusePaste(fn)`.
