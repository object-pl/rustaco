# Architecture

## Crates

| Crate | Status | Contents |
|---|---|---|
| `rustaco-core` | 1.0 | `TextModel` (rope buffer, version, undo history, change log) shared by several editors, per-editor `Cursors`, editing commands through `Editor`, `Document` for the single-editor case. Multi-cursor selections, change sets, undo grouping, word movement, clipboard, edit events. The diff and what a diff view needs from it (`diff_view`: marks, fillers, stepping, revert edits, collapsible stretches). No UI, no I/O, builds for `wasm32-unknown-unknown`. |
| `rustaco-view` | 1.0 | Renderer-agnostic layout: viewport, scrolling, visual columns with tabs and wide chars, hit testing, display list (text runs, carets, selection rects). Lays out visible lines and visible columns only. The markdown of hover cards (`markdown`). The `Painter` trait (`paint`: rectangles, glyph runs with a style id, clipping) and `paint_frame`, which draws a `Frame` into it with the colours of a `Palette`; frontends implement only the trait. |
| `rustaco-web` | internal | `wasm-bindgen` frontend, without tree-sitter. Frames are painted through `rustaco_view::paint::Painter` (`src/paint.rs` holds its two backends) with: WebGL2, the default, where Rust turns the whole frame (rectangles and glyphs from an atlas texture, back to front) into one buffer that JS reads from WASM memory and draws with one call, and the 2D canvas, used without WebGL2 or after the context is lost. `web/rustaco.js` forwards DOM events (keyboard through a hidden `textarea`, so IME and dead keys work), loads language modules and passes edits and highlights between them and the editor. |
| `rustaco-syntax` | 1.0 | Language catalog (detection, comment and bracket configuration) and themes in the TextMate scope model, always available; VS Code theme files behind `vscode-theme`. Behind the `engine` feature: incremental tree-sitter parsing driven by `EditEvent`, resumable parsing within a time budget, highlighting of requested lines, 17 tree-sitter grammars; SQL, Kotlin and Dockerfile go through the TextMate tokenizer (feature `textmate`). |
| `rustaco-syntax-wasm` | internal | Browser language module: one WASM file per language pack, loaded on first use. In the worker it is a language server (`LanguageServer`, an `LspServer` around `rustaco_syntax::SyntaxService`); on the main thread, without workers, the same engine is called directly (`Highlighter`), taking edits and returning highlights as plain data. |
| `rustaco-lsp` | 1.0 | LSP client over any byte streams (a server's stdio): handshake with position encoding negotiation, incremental sync from edit events, every editor feature's request mapped to char offsets. The client's protocol is `Session` (no I/O); `LspClient` runs it over a blocking connection on the desktop, and the browser runs it in the editor's wasm (`LspSession`), with `web/lsp.js` carrying the strings and registering providers. The server side: the `LanguageService` trait (every feature in char offsets, defaults answering nothing) and `LspServer`, which serves an implementation without doing I/O itself (`handle_json` for a worker, `serve_stdio` for a program). |
| diff | 1.0 (in `rustaco-core`) | `rustaco_core::diff` (Myers line diff with a char-level pass, moves, a time budget) and `web/diff.js` (side-by-side and inline views). |
| `rustaco-markdown` | later | Markdown rendering, postponed until after the first release. |
| `rustaco-input` | 0.1 | The input controller of a text area without a windowing system: one normalized event type (keys with modifiers, text, IME, pointer, touch, wheel), keymap context, page and vertical moves through `View::vertical_target`, IME preedit and commit, click counting, drag selection, reveal after an edit. Touch (`touch`): tap, drag-scroll with inertia, long press, selection handles as data, all on event time and `tick`. IME surrounding text (`ime`): the window of the document handed to a platform input method and the diff that applies its changes back. Accessibility data (`access`): the caret's line, selection, context lines and diagnostic as plain data. Depends on `rustaco-core` and `rustaco-view` only. |
| `rustaco-desktop` | 0.4 | Native frontend: `winit` events, the same `Frame` drawn in software into a pixel buffer with glyphs from a system monospace font (`fontdb`, `fontdue`), clipboard through `arboard`, IME through winit, input handling in `rustaco-input`, drawing through the `Painter` trait, highlighting on a background thread. `examples/editor.rs` opens and saves files and talks to an LSP server. |

## Rules for the core

- A `TextModel` holds the text and the undo history; each editor holds its own `Cursors`. The model keeps no references to editors or other consumers. They read its change log by version (`changes_since`, `events_since`) and catch up when they next need the text; a consumer more than 1024 change sets behind gets `Stale` and resyncs from the full text.
- Undo and redo act on the model, whichever editor triggers them. The editor that made the change gets its selections back; other editors' cursors follow the text.
- A cursor at another editor's insertion point stays before the inserted text.
- Text is addressed by char offset. UTF-16 positions (LSP, JS) and bytes/points (tree-sitter) are converted in `position.rs` and nowhere else.
- Every text change goes through `ChangeSet` and `TextModel::apply`. Each applied change set logs one `EditEvent` per edit, last edit first, in char, byte, point and UTF-16 units. LSP `didChange` and `Tree::edit` consume them without seeing the old text.
- `version` increases with every applied change set, including undo and redo.
- Recognised line terminators are `\n`, `\r\n` and `\r`. `\r\n` is a single step for cursor movement and deletion. No cursor or edit boundary stays between `\r` and `\n`: such a position has no line/column form, so it could not be reported to LSP servers. Edits there are widened to the whole pair with the text adjusted, so the result is the same.

## Rules for the view

- Vertical geometry goes through `View::line_top` and `View::line_at_y` only. Each line has its own height in a `HeightMap` with prefix sums (wrapped lines take several rows, folded lines none, view zones add blocks between lines); diff filler blocks and inline widgets use it. Frontends call only these two functions.
- Frontends draw a `Frame` and never measure text or walk the rope.

## Syntax highlighting in the browser

The editor module contains no parser. Each language pack is a separate WASM module with the tree-sitter runtime and its grammars (`web/pkg/syntax-<pack>/`), loaded the first time a model uses one of its languages; a page that edits only Rust never downloads the C++ grammar. Measured gzipped sizes: editor 368 KB, language modules 235 to 630 KB (JSON smallest, C# largest; Mermaid, which has no grammar, 121 KB). Each module carries the language server and `serde_json`, 60 to 80 KB of that. Twenty grammars in one module would be about 2 MB.

In the worker the language module is a language server and the page is its LSP client (`web/lsp.js` on a transport over `postMessage`): edits go as incremental `didChange`, and a frame asks `rustaco/highlight` for its visible lines and gets quads of line, start column, end column and style id with the bracket pair at the caret. Folding, selection ranges and the outline are the standard requests; completion, definition, references and rename are registered as providers. On the main thread the module receives edits as data (`Model.editsSince`: nine numbers per edit plus the inserted text) and returns the same quads. No shared memory and no callbacks.

Where workers are available the language modules run in one Web Worker (`web/rustaco-worker.js`) shared by all models on the page, one language server per module. The page sends each model's edits as they happen; each frame asks for the highlights of its visible lines and the bracket pair at the caret, and the answer is matched to the model version it was asked for, so one that arrives after the next edit is dropped. When a parse running between messages catches up, the server sends `rustaco/parsed` and the page asks again. Meanwhile the editor draws the previous highlights, moved with the edits. Search runs there too, on a text copy kept by the editor module (`TextReplica`), so re-running a search after each typing pause costs the page nothing. Questions that need an answer at once (is the caret inside a string, for auto-closing pairs) are answered from the highlight styles already on screen. Without workers (or with `setWorkersEnabled(false)`) the modules run on the main thread in time slices, as described next. Native frontends get the same protocol on a thread: `rustaco_syntax::BackgroundSyntax`.

tree-sitter's incremental reparse walks the top-level nodes of the file, so its cost grows with their number: about 30 ms for 25,000 Rust functions, 500 ms for 100,000 top-level statements. Parsing therefore runs in slices: each frame gives the module 4 ms, a halted parse resumes on the next frame, and until it finishes the editor highlights from the previous tree shifted by the edits. Measured per keystroke in a 100,000-line Rust file, Chromium: parse 3.8 ms (the budget), highlight 2.3 ms, drawing 2.0 ms, the rest under 0.5 ms; Firefox is about 30% slower.

Pattern priority: when several patterns capture the same node, the more specific pattern wins, counted as the nodes and predicates the pattern requires; between equally specific patterns the later one wins. Neither plain order fits the bundled queries: Python lists a method pattern before a property pattern for the same node but its generic `(identifier) @variable` first, and Go puts its generic captures after the specific ones.

## Performance

Measured in Chromium with the release WASM build on a 1,000,000-line file (54 MB):

- loading the text: 820 ms;
- a keystroke including a full frame render: 0.46 ms;
- with highlighting in the worker, a keystroke in a 10 MB Rust file while a search for a word with 20,000 matches stays active: 0.7 ms in Chromium, 0.8 ms in WebKit, 1.3 ms in Firefox (median of batches; nearly all of it is drawing the frame);
- a scroll frame: under 0.1 ms.

Budgets (checked by `scripts/check-size.sh`): the editor module under 1 MB gzipped (now 368 KB with the LSP client), each language module under 700 KB gzipped. SQL's tree-sitter grammar compiles to 1.2 MB and is left out of the browser build.

## Known gaps

- Goal columns for vertical movement count chars, not visual cells.
- Wide chars are positioned at two cells; a glyph wider or narrower than its cells overlaps or leaves a gap, but the text after it stays on the grid.
- Text is a fixed cell grid: no proportional fonts, ligatures or per-cluster measurement in `rustaco-view`.
- `rustaco-desktop` draws in software with `fontdue`: no shaping, bold or italic faces, font fallback or AccessKit, and no gutter UI beyond line numbers, no minimap, find widget or completion list. IME was not tried with a real input method, and macOS and Linux were not tried (see the phase 11 summary in ROADMAP.md).
- The browser's screen reader mirror (a textarea holding the caret's line) has not been checked manually with NVDA or VoiceOver.

## Licensing rules

Rustaco is MIT-licensed and everything it depends on or ships must allow that without conditions on the user's code.

- Allowed for dependencies and bundled files (grammars, queries, themes, data): MIT, MIT-0, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, Unicode-3.0, Unicode-DFS-2016, 0BSD, CC0-1.0, BSL-1.0 (Boost; the Windows clipboard crates under `arboard` in the desktop frontend).
- Not allowed: GPL, LGPL, AGPL, MPL, EPL, CDDL, SSPL, any license with copyleft or field-of-use restrictions, and files without a license.
- `deny.toml` enforces the list for Rust crates; CI fails on a violation.
- Bundled non-crate files are listed in `THIRD_PARTY.md` with source URL, commit and license, and their license texts ship with the package.
- Apache-2.0 components require keeping their NOTICE files; the build copies them into the package.
