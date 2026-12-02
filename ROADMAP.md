# Roadmap

This plan covers the work from the first v0 to a release whose feature set matches Monaco as a code editor, plus a native frontend and a diff editor. Priority goes to syntax highlighting and language support; that work starts right after the engineering base. Phases are ordered by dependency, and each ends with a check that is run before the next one starts. Sizes: S is up to a week of one person's work, M is two to four weeks, L is more than a month.

Done: phases 0 to 11 (all 2026-11-21) and phase 13 (2026-11-22). Phase 12 done (2026-11-23): the API was reviewed and frozen as 1.0.0 (`docs/api-review.md`, decisions at the end).

Release 1.1.0 (prepared 2026-12-02, for the Phenome Volumetric editor, which replaces Monaco with Rustaco):
- Languages: WGSL (`wgsl`) and the Phenome Language (`phl`, `phsim`, `phd`, `phproj`) through tree-sitter, each with a golden file and a browser pack. Both parsers are vendored as C sources in `crates/rustaco-syntax/grammars/` (see `THIRD_PARTY.md`). All 22 languages highlight.
- `readOnly` option (`setOptions`, `createEditor`): the user's edits do nothing in that editor; selection, copy, find, navigation and hover work. Native side: `Cursors::set_read_only`, `Document::set_read_only`, `DesktopEditor::set_read_only`.
- Markers: `setModelMarkers(model, owner, markers)`, `getModelMarkers`, `MarkerSeverity`, drawn like LSP diagnostics, shown in the hover next to a hover provider's text, F8 and Shift+F8 through them. The LSP client's diagnostics are now markers of the owner `lsp:<languageId>`.
- Versions: `rustaco-core`, `rustaco-view`, `rustaco-syntax` and `rustaco-lsp` 1.1.0, `rustaco-desktop` 0.5.0, npm `rustaco` 1.1.0. API changes are in `rustaco-core` (read-only editors, F8 bindings) and `rustaco-syntax` (features `wgsl` and `phl`); `rustaco-view` and `rustaco-lsp` only follow the version of `rustaco-core`.
- Not done: a `//` comment in PHL (the grammar knows `#` only); LSP diagnostics keep their server-side severities 1 to 4 and map to marker severities.

Phase 12 notes:
- Done: guides for embedding in a web page and in a native application and for adding a language (`docs/`); a performance report from the repository's benchmarks (`docs/performance.md`); an API review with what to settle before 1.0 (`docs/api-review.md`); provider text is never parsed as HTML (tested), pastes above `maxPasteLength` are refused.
- Review after phase 13 (2026-11-23): the code review's ten findings fixed; an audit of the browser JS moved what computes from editor state into Rust in three batches (references rows, LSP edit mapping, semantic tokens, VS Code themes, hover markdown, paste decision, wheel and drag scrolling, key names, the diff view model, completion filtering), which also fixed five bugs (UTF-16 offsets taken as chars in three places, `#rgba` theme colours, reverting a diff change at the end of a text without a final line break). JS keeps the DOM, input events, the worker and WebGL.
- Repository: https://github.com/object-pl/rustaco (public; moved from theObjectCo on 2026-11-23, old links redirect), in every manifest. Project page: https://object-pl.github.io/rustaco/ (source in `site/`, built by `scripts/build-site.sh`, deployed to the `gh-pages` branch). GitHub Sponsors for object-pl has been applied for and waits for GitHub's approval (`.github/FUNDING.yml`).
- Published to crates.io on 2026-11-21 as 0.1.0: rustaco-core, rustaco-view, rustaco-syntax, rustaco-lsp, rustaco-desktop. npm got 0.1.0 afterwards. The crates package cleanly (`cargo publish --dry-run`). The browser packs depend on a patched `tree-sitter-language` that crates.io cannot carry, so they ship only in the npm package.
- 2026-11-22, after phase 13: the API review (`docs/api-review.md`) is brought up to date; internal fields are declared internal in `rustaco.d.ts`; `rustaco-lsp`'s blocking requests are settled by `Session`; manifests carry `keywords` and `categories`. Phase 13 changed `rustaco-core`, `rustaco-syntax` and `rustaco-lsp`, so the next publish needs a new version; `rustaco-lsp` passes `cargo publish --dry-run` only once the new `rustaco-core` is on crates.io.
- Decided 2026-11-22: version 0.3.0 now, the 1.0 freeze after a review of phases 12 and 13; `fuzzyScore` stays public (reversed on 2026-11-23: removed from the JS API, nothing in the editor used it). The five crates are on crates.io as 0.3.0 (2026-11-22). The npm package was packed as 0.3.0 but not published (maintainer's decision, 2026-11-22: wait for the review), so npm stayed at 0.1.0; 0.2.0 and 0.3.0 never reached it.
- Released 2026-11-23, tag v1.0.0: `rustaco-core`, `rustaco-view`, `rustaco-syntax` and `rustaco-lsp` 1.0.0 and `rustaco-desktop` 0.4.0 on crates.io, and the npm package `rustaco` 1.0.0 (npm versions: 0.0.0-stage, 0.1.0, 1.0.0).
- Done: the comparison with Monaco on the same files (`docs/performance.md`, last section, harness in `tests/bench-monaco/`): Rustaco loads as fast and scales the same, but spends about 1.5 times Monaco's main-thread time per keystroke; the causes are listed there.

Phase 11 summary:
- `rustaco-desktop`: a `DesktopEditor` that takes winit's keys, text, IME and mouse events, runs the same keymap and commands as the browser, highlights on a background thread (`BackgroundSyntax`, all grammars compiled in), and draws the view's `Frame` into a pixel buffer. Glyphs come from a system monospace font (`fontdb` finds Cascadia, Consolas, SF Mono, Menlo, DejaVu Sans Mono, ...; `fontdue` rasterizes) and are cached; clipboard through `arboard`.
- `examples/editor.rs`: opens a file, highlights it, saves with Ctrl+S, and with `--lsp <server>` talks to a language server over stdio (definition with F12, hover to the terminal, diagnostics count in the title). `RUSTACO_SNAPSHOT=file.bmp` saves a frame for checking the drawing.
- Check: a keystroke with a full 1400x900 frame on a 1,000,000-line file takes 0.47 ms (`examples/frame_timing.rs`), the same as the browser's 0.46 ms. IME events are wired through winit but were not tried with a real input method; macOS and Linux were not tried at all.
- Deviations: software rendering (`softbuffer` in the example) instead of `wgpu` with a glyph atlas, since the frame cost already matches the browser; `fontdue` instead of `parley`, so no shaping, ligatures, bold or italic faces, and no font fallback for chars missing from the monospace font. Not done: AccessKit, fold markers and the other gutter and overlay UI of the web frontend (minimap, find widget, completion list), and the `egui` and `iced` integration crates.

Phase 10 summary:
- `rustaco_core::diff`: Myers' O(ND) line diff in linear space over interned lines (optionally ignoring whitespace), a char-level pass inside changed blocks, moved blocks paired, and a time budget after which the rest is diffed coarsely but correctly.
- `web/diff.js`: the side-by-side view (two editors, filler blocks from view zones aligning the sides, synchronised scrolling) and the inline view (one editor, deleted lines as blocks between the lines with the original's syntax colours). Both sides stay editable; the diff runs in the worker and again 200 ms after an edit, and a result for an older text is dropped. Navigation between changes, reverting a change, collapsing unchanged stretches with the fold machinery.
- Check: two 100k-line files with 1,000 changed lines diff in the worker in 126 to 147 ms (124 ms native). Visual checks are pixel and layout probes plus screenshots taken during development, not stored screenshot comparisons.
- Not done: a histogram diff (Myers was enough for the timing goal). Shortcuts for next and previous change were added in phase 12 (Alt+F5, Shift+Alt+F5).

Phase 9 summary:
- `rustaco-lsp`: JSON-RPC with LSP framing over any byte streams (a server's stdio on the desktop), the initialize handshake with the position encoding negotiated (UTF-8 when the server offers it, UTF-16 otherwise), incremental `didChange` from the model's edit events, and every phase 8 request mapped to char offsets. Locations and edits in other documents keep their LSP coordinates for the host.
- `web/lsp.js`: the same client for the browser over a WebSocket (or any transport with `send` and `onMessage`). It registers the editor's providers for the server's capabilities, shows diagnostics as squiggles with their messages in the hover, layers semantic tokens over tree-sitter highlights, and hands `workspace/applyEdit` for documents it does not hold to the host (`onApplyEdit`).
- Hover and completion documentation render code blocks and inline `code`, bold and italic; code blocks are not highlighted yet.
- Check: rust-analyzer answers every request through the probe example (`cargo run -p rustaco-lsp --example probe -- rust-analyzer <file> <line:column>`), negotiating UTF-8. In the browser a test server behind a WebSocket (`tests/e2e/lsp-server.mjs`) drives sync, diagnostics, hover, completion, definition and rename in three browsers. typescript-language-server (with TypeScript 5; TypeScript 7 ships no `tsserver.js`) and pyright answer through the same example; pyright does not implement folding, selection ranges, semantic tokens or inlay hints and says so. Not checked: a real-world server over WebSocket, which needs a stdio-to-WebSocket bridge the project does not ship.

Phase 8 summary:
- Providers are registered from JS per language id with Monaco's function names (`web/languages.js`): completion, hover, signature help, definition, references, rename, formatting, code actions, document highlights, folding and selection ranges, document symbols, code lens, semantic tokens, inlay hints.
- UI for each: completion list with fuzzy filtering, matched chars marked and a documentation pane; hover card; parameter hints with the active argument; go to definition (F12, Ctrl+click); references in a peek view under the line; rename box with reject reasons; formatting; lightbulb and code action menu; highlights of a symbol's uses; code lenses as view zones; semantic tokens drawn over the syntax styles; inlay hints that push the text right, with carets and clicks measured around them; quick outline.
- Built in, without providers: completion from the words of the file, outline from the syntax tree (functions, classes, structs, impls, modules, constants), folding and selection ranges from phases 2 to 5.
- Snippets: VS Code syntax with tab stops, nested placeholders, choices (offered as a list), variables, mirrors edited as multi-cursors; Tab and Shift+Tab between stops.
- Check: `web/demo-language.js` implements a toy language with every provider, and `tests/e2e/specs/features.spec.js` and `providers.spec.js` drive each feature through it in three browsers.
- Not done: per-language snippet files bundled with the language packs (snippets come from completion providers or `insertSnippet`); a peek view for definitions (Alt+F12); go to definition into another document is handed to the host through `onOpenLocation`.

Phase 7 summary:
- One Web Worker per page runs every model's language module and search; native frontends get the same protocol on a thread (`BackgroundSyntax`). Edits go over as they are made, replies carry the model version and stale ones are dropped; the editor draws the previous highlights moved with the edits until fresh ones arrive. The main-thread path stays as the fallback (no workers, or `setWorkersEnabled(false)`).
- Auto-closing inside strings and comments is decided from the highlight styles on screen; expand selection and fold regions ask the worker and apply the answer when it comes.
- To keep keystrokes cheap with many search matches: decorations map only those near an edit, overview ruler marks are cached and merged and recomputed once typing pauses, search returns at most 19,999 matches (as Monaco does), indentation guides no longer rescan blank regions.
- Check: a keystroke in a 10 MB file, with parsing and an active search in the worker, costs the main thread 0.7 to 1.0 ms in Chromium (median of batches; single runs on a loaded machine reach 1.5 ms) and 0.8 ms in WebKit. Firefox needs 1.2 to 1.4 ms, nearly all of it drawing the frame on the canvas; caching each line's image was tried and made every engine slower, and so was drawing one text call per colour and line: it cut a frame's `fillText` calls from 560 to 245 without a measurable gain, because the cost follows the glyphs drawn (about 2,700 per screen), not the calls. Text drawing is about 1.1 ms of Firefox's frame; going lower means drawing fewer glyphs per keystroke, which needs redrawing only changed lines on a retained canvas. The test's bounds are 1.5 ms (2 ms in Firefox), so the 1 ms goal is met only in typical runs of Chromium and WebKit. The diff computation named in this phase moves to phase 10 with the diff editor.

Phase 6 summary:
- Input through `beforeinput` (typing, virtual keyboard deletes, undo and redo from the OS), with a textarea diff where it cannot be cancelled; IME composition replaces itself step by step in the model, underlined, and undoes as one step. Dead keys reach the editor either as a composition or as one composed char, and both paths are handled; no test drives real dead keys.
- The hidden textarea mirrors the caret's line and selection with ARIA labels (VS Code's method); the high-contrast theme is from phase 2.
- Clipboard: multi-cursor copies carry their pieces and paste back one per cursor; copy writes HTML with syntax colours.
- Mouse: draggable scrollbars, auto-scroll past the edges, moving and copying text by drag, the browser's own context menu, middle-click paste on Linux.
- Find widget with match count, case, whole word and regex toggles, and replace.
- Packaging: `scripts/pack-web.sh` builds an npm package (ESM, hand-written TypeScript types in `web/rustaco.d.ts`, language modules as separate files); browser tests cover a strict CSP page and an editor inside Shadow DOM.
- Not done: the manual screen reader check with NVDA and VoiceOver needs a person at the machine. Firefox ignores clipboard data in synthetic events, so the multi-cursor clipboard test runs in Chromium and WebKit only; middle-click paste has no automated test (the CI browsers do not run on Linux desktops with a primary selection).

Phase 5 summary:
- A height map (chunked per-line heights with prefix sums) holds every line's own height: rows times the line height plus view zones. Folds are taken out on top of it, so folding never rewrites it.
- Folding: regions from the syntax tree (bracket pairs, multi-line comments, markdown sections) or from indentation, both for Python and YAML; gutter markers, placeholders, Monaco's fold keys; carets step over folds and a caret landing inside opens one.
- Word wrap at the viewport's width, with indented continuation rows; carets, selections, hit testing and vertical moves (by row, keeping an x goal) work per row. A wrapped frame at the middle of a 1,000,000-line file lays out in about 0.16 ms.
- Decoration types (background, solid, wavy or dotted underline, whole-line band, gutter bar, overview ruler mark) and decoration collections in the JS API; find matches on the overview ruler.
- Minimap with a slider (click and drag scroll), sticky scroll from the foldable regions, view zones, content widgets and overlay widgets (DOM nodes placed over the canvas).
- Deviations: text stays on a monospace grid. Chars outside ASCII get runs of their own placed on the grid, which ends the drift after CJK and emoji, but proportional fonts and ligatures are not supported and the `TextMeasurer` trait was not built; that work moves to phase 11, where `parley` measures text anyway. Wrapping is computed for all lines when it is turned on or the width changes (0.3 to 0.45 s for 1,000,000 lines in the benchmark) instead of lazily with estimated heights. Inlay hints (virtual text in the projection) move to phase 8 with their provider. Visual checks are pixel probes in the browser tests, not full screenshot comparisons.

Phase 4 summary: matching bracket highlight and jump (Ctrl+Shift+\), partners taken from the syntax tree, so brackets in strings never match code, with a text scan for languages without a tree; bracket pair colours by depth (three colours, from the theme); indentation guides with the cursor's block marked; highlighting of other occurrences of the word at the cursor; whitespace marks; rulers. Not done: bracket pair guides (lines joining a pair), occurrence highlighting scoped by locals queries (the bundled grammars ship few of them; whole-word matching is used).

Phase 3 summary:
- Decorations that follow edits; command registry with VS Code ids; keymaps as data (when clauses, chords, macOS variants, user overrides, default and JetBrains presets, AltGr-safe); grapheme-cluster movement; line operations; indent and outdent; comment toggling from the language catalog; auto-closing and surrounding pairs, not opened inside strings and comments; Enter that indents after brackets (and after `:` in Python and YAML) and splits bracket pairs; Ctrl+D and select all occurrences; column selection; cursor undo; expand and shrink selection along the syntax tree; case changes; trim trailing whitespace; find and replace with regex, case and whole-word options, capture groups. Status of every Monaco keybinding: docs/keybindings.md.
- Deviations: indentation on Enter uses bracket and suffix rules (as VS Code's language configurations do) instead of tree-sitter indent queries, which most bundled grammars do not ship; regex search uses `regex-lite` on a copy of the text instead of `regex-cursor` on the rope, to keep the editor module small (175 KB gzipped), so Unicode classes such as `\p{L}` are not supported.

Phase 2 summary:
- tree-sitter and its C grammars build for `wasm32-unknown-unknown` (several grammars needed a patched `tree-sitter-language`, see vendor/README.md); one language module per pack, loaded on demand; incremental and time-sliced parsing; highlighting of visible lines; language injections.
- An own TextMate tokenizer modelled on `vscode-textmate` (syntect reads only Sublime grammars) with VS Code grammars for SQL, Kotlin and Dockerfile.
- All 20 languages highlight: 17 through tree-sitter, 3 through TextMate (22 and 19 since 1.1.0). Golden files in `crates/rustaco-syntax/tests/golden/` pin the output for each.
- Themes in the TextMate scope model with VS Code theme import (token colours and editor colours), bundled dark, light and high-contrast themes; the high-contrast theme keeps every token colour above 7:1.
- License audit: THIRD_PARTY.md and licenses/, NOTICE files shipped for Apache-2.0 grammars.
- Carried to phase 7: "a keystroke in a 10 MB file under 1 ms on the main thread". With parsing time-sliced in the main thread a keystroke costs 7 to 13 ms (4 ms of it parsing) on a 100,000-line file; the language module interface is built to move into a worker.

## Decisions

| # | Question | Proposal | Affects |
|---|---|---|---|
| D1 | Public API: compatible with Monaco's API, or modelled on its concepts only? | Concepts only (models, editors, decorations, commands, providers). A compatibility shim for the most used calls can come after the release. | Phases 6, 8 |
| D2 | Syntax highlighting engine | Decided: hybrid. Tree-sitter is the main engine and the source of every structural feature; TextMate grammars (through `syntect` with the pure-Rust `fancy-regex`) cover languages without a tree-sitter grammar and load on demand. Themes use TextMate scopes, so VS Code themes work with both engines. | Phase 2 |
| D3 | Background work in the browser: Web Workers with message passing, or WASM threads? | Workers with message passing. WASM threads need `SharedArrayBuffer`, so the host page must be cross-origin isolated, which many embedders cannot do. | Phases 2, 7, 10 |
| D4 | Right-to-left text and mobile (touch, virtual keyboards): in scope for the first release? | Out of scope. The text measurement layer from phase 5 is designed so bidi can be added later. | Phases 5, 6 |
| D5 | Desktop text stack | `winit` + `wgpu` + `parley` (shaping, font fallback, bidi) + glyph atlas, AccessKit for accessibility. | Phase 11 |
| D6 | Browser text renderer | Decided 2026-11-22: WebGL2 with a glyph atlas, the 2D canvas as fallback. Measured against the canvas and DOM rows (`docs/performance.md`, text layer section). | Phase 6 |

Markdown rendering is postponed; see "Later" at the end.

## Phase 0: engineering base (S)

- CI: `cargo test`, `clippy -D warnings`, `rustfmt --check`, a wasm32 build, a gzip size check of the WASM module (fails above budget), `cargo-deny` for licenses and advisories.
- Property tests (`proptest`): random edit sequences on `Document` compared with a plain `String` model; undo followed by redo returns the same text and selections; `ChangeSet::map` agrees with applying the change.
- `cargo-fuzz` targets for `ChangeSet` and the position conversions.
- Criterion benchmarks: load, keystroke, frame layout on 1M lines. CI records the numbers so regressions are visible.
- Playwright setup for end-to-end tests of the web frontend in Chromium, Firefox and WebKit.

Check: CI is green on every push, and the benchmarks run.

## Phase 1: split the model from the view state (M)

v0 keeps selections inside `Document`. The diff editor and split views show one text in two editors with separate cursors, so this has to change before anything is built on top.

- `TextModel`: rope, version, line ending, options, language id, undo history. Shared by every editor that shows it.
- `CursorState` per editor: selections, goal columns. Undo entries store the cursor state of the editor that made the change, as Monaco does.
- An edit in one editor moves the cursors of other editors showing the same model.
- Tab size and indentation options move from `rustaco-view` constants to the model.

Check: two views on one model, an edit in one keeps the other's cursors in place relative to the text; property tests pass.

## Phase 2: syntax highlighting and languages (L)

**Spike first (S).** Confirm that tree-sitter and its C grammars build for `wasm32-unknown-unknown` and that grammars can be loaded on demand, so the base bundle does not carry every language. If on-demand loading fails, the fallbacks are a fixed bundled set compiled in, or `web-tree-sitter` in the browser behind the same Rust interface. This is the largest technical risk in the plan, so it goes first.

**`rustaco-syntax` crate:**
- incremental parsing driven by `EditEvent` (the byte and point coordinates are already in it);
- highlight queries mapped to style ids through `rustaco_view::Styler`; only visible lines are queried;
- language injections: SQL in strings, CSS and JS inside HTML, code blocks inside markdown files;
- a time budget per parse: on a large file the first parse runs in slices between frames, and the previous tree's highlights stay on screen until the new tree is ready; above a configurable size, syntax is off;
- parsing moves to a worker in phase 7 behind the same interface.

**Language registry.** Detection by file extension, file name and first line (shebang, modelines). Each language is a package: grammar, queries (highlights, injections, folds, indents, locals), and a language configuration (comment tokens, bracket pairs, auto-closing pairs, indentation rules, word pattern). The browser loads a package on first use.

**TextMate fallback.** Languages without a usable tree-sitter grammar are tokenized by `syntect` (MIT) with `fancy-regex` (MIT), which builds for WASM without the C Oniguruma library. Tokenizing keeps a state per line and, after an edit, re-tokenizes from the edited line until the state matches the stored one. The engine and each grammar load only when a file needs them. VS Code ships grammars as JSON `.tmLanguage.json`; a build step converts them to the format `syntect` loads. Grammars that use Oniguruma features `fancy-regex` lacks are listed by the converter and fixed or dropped. A TextMate file gets colours; folding falls back to indentation, and other structural features are off.

**Themes.** Themes use TextMate scopes, the format of VS Code themes, so existing VS Code themes load directly. Tree-sitter capture names are mapped to scopes (`keyword` to `keyword.control`, `function.method` to `entity.name.function.member`, ...) by a table shipped with each language package, so one theme colours both engines. Light, dark and high-contrast themes are bundled. The canvas and desktop renderers read the same theme.

**Initial language set (20):** Rust, C, C++, C#, Go, Java, Kotlin, Python, JavaScript, TypeScript, TSX, JSON, HTML, CSS, SQL, Bash, YAML, TOML, Markdown (highlighting only), Dockerfile. More languages are added as packages without changes to the editor.

**License audit.** Every bundled grammar, query file, TextMate grammar and theme is listed in `THIRD_PARTY.md` with its source URL, commit and license, and only licenses from the allowlist in ARCHITECTURE.md are accepted. Tree-sitter grammars are mostly MIT. Helix queries (MPL-2.0) are excluded; nvim-treesitter queries (Apache-2.0) are allowed. VS Code's own grammars are MIT, but several are copied from other projects under their own licenses, so each one is checked separately. Where no permissively licensed source exists, the grammar or queries are written from scratch.

Check: all 20 languages highlight correctly on sample files (screenshot tests); a keystroke in a 10 MB file stays under 1 ms on the main thread; the base WASM bundle stays within budget with grammars loaded separately.

## Phase 3: core completeness (L)

**Decorations.** An interval tree of ranges that follow edits (sticky before, after or both). Diagnostics, search matches, diff hunks, folding ranges, snippet placeholders and inlay hints all store their ranges here. Lookup by visible line range costs O(log n + k).

**Commands and keybindings.** Every action from the frontends goes through a command registry with string ids; the frontends send key events, never call editing functions directly.
- Keybinding table: key combination, command id, arguments, `when` condition over context keys (`editorFocus`, `hasMultipleSelections`, `findWidgetVisible`, the language id, ...).
- Chords (`Ctrl+K Ctrl+C`), with the pending first key shown to the user.
- Keys identified by `KeyboardEvent.code` with a layout map, so shortcuts work on non-US layouts (Polish programmer, German, French AZERTY) and AltGr characters are not swallowed as shortcuts.
- Platform variants in one entry (Ctrl on Windows and Linux, Cmd on macOS).
- Keymaps are data files: a default keymap matching VS Code and Monaco, user overrides on top, a host can load its own keymap at runtime. A JetBrains-style keymap is the second bundled preset, to prove the format.
- The dispatcher supports modes (a mode is a set of context keys plus a keymap layer), so a modal keymap such as Vim can be added later without changes to the core.

**Editing operations:**
- grapheme cluster movement and deletion (`unicode-segmentation`);
- move, copy, delete, join and duplicate lines;
- indent and outdent selections (Shift+Tab);
- toggle line and block comments, using the language configuration from phase 2;
- auto-closing and auto-surrounding pairs, typing over a closing char, skipping pairs inside strings and comments (from the syntax tree);
- indentation on Enter from the indent queries, with the v0 copy-the-previous-line rule as the fallback;
- add the next occurrence (Ctrl+D), select all occurrences;
- column (box) selection with Alt+Shift+drag and keyboard;
- expand and shrink selection along the syntax tree;
- case changes, trim trailing whitespace, line ending conversion;
- cursor undo (Ctrl+U).

**Search.** Find and replace over the rope without copying it to a string (`regex-cursor`, the approach Helix uses), regular expressions with capture groups in replacement, case and whole-word options, search inside the selection. Matches are stored as decorations; search over a large file runs in chunks and does not block input.

Check: property tests cover every new operation; a table of Monaco keybindings is checked off command by command.

## Phase 4: syntax-aware view features (M)

Small features that build on phases 2 and 3 and make the editor feel complete for code:
- matching bracket highlight and jump to bracket, from the syntax tree;
- bracket pair colours and bracket pair guides;
- indentation guides, with the active scope highlighted;
- highlight of other occurrences of the word under the cursor, scoped by the locals query where available;
- whitespace rendering, rulers.

Check: screenshot tests for each feature in three languages.

## Phase 5: view model (L)

The largest piece of architecture after the core. Folding, wrapping, diff and inline widgets depend on it.

- **Text measurement.** A `TextMeasurer` trait supplied by the frontend: the web uses `measureText` with a per-cluster cache, the desktop uses `parley`. This replaces the fixed `char_width` from v0, fixes the CJK drift and handles fonts with ligatures.
- **Projection from model lines to view lines.** Word wrapping, folded ranges and virtual text (inlay hints) are applied here. Coordinate conversion goes both ways: model position to view position and back.
- **Height map.** Prefix sums over view line heights plus blocks between lines (Monaco's view zones). Diff filler, code lens and inline widgets use it. Wrapping on a huge file is computed lazily in chunks, with estimated heights for lines not yet measured.
- **Folding.** Ranges from the folds queries (phase 2), indentation as the fallback, LSP ranges later; fold markers in the gutter.
- **Decoration rendering.** Inline styles (backgrounds, underlines, wavy underlines), line and gutter decorations, the overview ruler in the scrollbar.
- **Minimap** drawn from the same frame data at a reduced scale.
- **Sticky scroll:** the headers of enclosing scopes (function, class) stay pinned at the top, taken from the syntax tree.
- **Widgets.** Content widgets anchored to a text position (hover, completion, parameter hints), overlay widgets (find bar), with an API both frontends implement.

Check: a 1M-line file with wrapping on renders a frame in under 2 ms; property tests for the projection round trip; screenshot tests for each visual feature.

## Phase 6: web frontend, complete (L)

- Input through `beforeinput`; IME composition drawn inline with an underline; dead keys; Firefox and Safari differences covered by tests.
- Accessibility: the hidden textarea mirrors the current line and selection so screen readers can read them (the method VS Code uses), ARIA labels, a high-contrast theme, full keyboard operation.
- Clipboard: per-cursor metadata, so copy and paste with several cursors restores the split; copying as HTML with syntax colours.
- Mouse: draggable scrollbars, auto-scroll while dragging past the edge, text drag and drop, context menu, middle-click paste on Linux.
- Find widget with match count, regex, case and word toggles, replace.
- Packaging: an npm package with ESM, hand-written TypeScript types for the public API, language packages as separate files loaded on demand, several editors on one page sharing one WASM module, works inside Shadow DOM and under a strict CSP.

Check: Playwright suite on three browsers covering typing, IME (simulated composition events), clipboard, mouse; manual check with NVDA and VoiceOver.

## Phase 7: background processing (M)

- Workers in the browser, threads on the desktop, one interface for both.
- The model sends `EditEvent`s to the worker; results (syntax trees and highlights, diff, search matches) come back tagged with the model version they were computed for, and stale results are dropped.
- Parsing from phase 2 moves here; the time-sliced main-thread path stays as the fallback when workers are unavailable.

Check: typing in a 10 MB file while search and parsing run keeps keystrokes under 1 ms on the main thread.

## Phase 8: provider API (M)

Language features are defined as providers, independent of LSP: completion, hover, signature help, definition, references, rename, formatting, code actions, document highlights, semantic tokens, inlay hints, folding ranges, selection ranges, document symbols, code lens. In the browser, a host registers them from JS (like Monaco's `registerCompletionItemProvider`); LSP in phase 9 is one implementation.

Built-in providers that need no server, computed from the syntax tree: document symbols (outline), word-based completion from the open file, folding ranges, selection ranges.

The UI for each provider comes here: completion list with fuzzy filtering and a documentation pane, hover card, parameter hints, peek view for references, rename box, lightbulb for code actions.

**Snippets.** Tab stops, placeholders, choices, variables, nested placeholders; used by completion. Each language package can carry its own snippets.

Check: a demo language implemented entirely in JS providers exercises every feature.

## Phase 9: LSP client (M)

- JSON-RPC over a transport trait: stdio on the desktop, WebSocket or a JS callback in the browser.
- Lifecycle, capability negotiation, position encoding (UTF-16 by default, UTF-8 when the server offers it; both conversions exist in the core).
- Incremental `didChange` from `EditEvent`.
- Every phase 8 provider backed by its LSP request; semantic tokens layered over tree-sitter highlights; `workspace/applyEdit` and multi-file edits passed to the host, because the component edits one model at a time.
- Hover and completion documentation: plain text and code blocks with highlighting; full markdown waits for the postponed markdown work.

Check: rust-analyzer, typescript-language-server and pyright work through the desktop example; one server works in the browser over WebSocket.

## Phase 10: diff editor (L)

- Line diff (histogram algorithm, own implementation or `imara-diff`) with a char-level pass inside changed lines; ignore-whitespace option; detection of moved blocks.
- Side-by-side view: two editors on two models, scroll synchronised, filler blocks from the height map aligning the sides.
- Inline view: one editor, deleted lines drawn as read-only blocks between lines, with syntax highlighting.
- Both sides editable; the diff is recomputed in the worker after edits, with a timeout that falls back to a coarser diff on very large inputs.
- Navigation between changes, reverting a hunk, collapsing unchanged regions.

Check: diff of two 100k-line files completes in the worker under 1 s; screenshot tests for both views.

## Phase 11: desktop frontend (L)

- `winit` window, `wgpu` renderer drawing the same `Frame`, glyph atlas, `parley` measurement.
- IME through winit, clipboard through `arboard`, accessibility through AccessKit.
- Grammars compiled in natively, without the on-demand loading the browser needs.
- An example application that opens files and talks to LSP servers over stdio.
- Integration crates for `egui` and `iced` after the core frontend is stable.

Check: the example application edits a 1M-line file at the same speed as the browser frontend; IME works on Windows, macOS and Linux.

## Phase 12: release (M)

- API review and freeze; semver from 1.0.
- Documentation: API reference, embedding guide for the web and the desktop, a guide for adding a language package.
- Publishing to crates.io and npm.
- Security: sanitising hover HTML, limits on pasted and loaded input sizes.
- Final performance report against Monaco on the same files.

## Phase 13: language services in Rust (M)

Every language feature reaches the editor through LSP, and services written in Rust run the same code in three places: inside the editor, in a browser worker, as a program on stdio. Highlighting and per-keystroke reactions (brackets, indentation, auto-closing) stay local and synchronous with the frame; frame-synced highlighting from a worker becomes a custom method (`rustaco/highlight`) next to the standard ones.

1. `LanguageService` trait and `LspServer` in `rustaco-lsp`. Done 2026-11-22: the server takes messages in and gives messages out without I/O, keeps open documents as `TextModel`s fed by `didChange`, hands the service char offsets and edit events, negotiates UTF-8 or UTF-16, drops queued requests on `$/cancelRequest` and flags the running one. `serve` and `serve_stdio` run it on a byte stream; `examples/keywords.rs` is a stdio server. Check: the crate's own client drives a test service through `serve` over pipes (`tests/server.rs`).
2. The client's core without I/O. Done 2026-11-22: `Session` in `rustaco-lsp` builds every request and decodes every answer; `LspClient` runs it over stdio, and the editor's wasm runs it as `LspSession`, so `web/lsp.js` only carries strings, keeps promises and registers providers (its API is unchanged). It costs the editor module about 55 KB gzipped (295 to 350 KB); JS's own client was 6 KB, and a lazily loaded module would have been 99 KB. The browser LSP, provider and feature tests pass in three browsers.
3. The language modules served as `LanguageService`s in the worker. Done 2026-11-22: `rustaco_syntax::Engine` puts tree-sitter, TextMate and Mermaid behind one interface, `SyntaxService` serves it, and each language module runs as one `LspServer` in the worker (`LanguageServer` in `rustaco-syntax-wasm`). The page reaches it through `web/lsp.js`'s client on a worker transport: `didOpen` and `didChange`, symbols, folding and selection ranges through the standard requests, frame highlights through `rustaco/highlight`, `rustaco/status` and the `rustaco/parsed` notification. JS parses the answers of raw requests itself (0.014 ms per frame reply instead of 0.25 ms through the wasm session). Without workers the modules still run on the main thread through `Highlighter`. Check: on DESKTOP-MZ1 a keystroke on the 10 MB file costs 0.50 to 0.56 ms in Chromium against 0.48 to 0.52 ms before, Firefox 0.5 ms and WebKit 0.4 ms in both (their timers round to 0.1 ms). Cost: every language module carries the server and `serde_json`, 60 to 80 KB gzipped more (Rust 268 to 346 KB).
4. Mermaid as the first new service. Done 2026-11-22: a line tokenizer (`rustaco_syntax::mermaid`; diagram types, directions, keywords, links, shapes with their labels, edge labels, `:::class`, comments and directives) and completion of diagram types on the first line, directions after `graph`, `flowchart` and `direction`, node ids of the document, keywords, and the node shapes as snippets after an id. The `mermaid` pack is 121 KB gzipped; `.mmd` and `.mermaid` files are detected.
5. A tree-sitter layer for every language. Done 2026-11-22: `rustaco_syntax::locals` works from node kinds and fields only, so it covers every grammar without queries. Completion offers the grammar's keywords (its anonymous word tokens) and the file's names, nearest first; definition finds the declaration whose scope holds the use (innermost scope wins), references are the uses in that scope, rename checks the new name and edits them. Names after `.` and `::` and the methods and fields declared in a class, impl or struct are members, kept apart from locals of the same name (`counter.total()` goes to `fn total`, not to `let total`; fixed 2026-11-23 after the first manual check). The editor registers these as providers for each language whose module opens in the worker (`setLanguageServicesEnabled(false)` turns that off). Not done: shadowing inside one scope, names across files, and injected languages (the script inside HTML). Check: `tests/e2e/specs/services.spec.js` (outline, definition, references, rename with F2, completion, Mermaid colours and completion) in three browsers; unit tests for Rust, Python and JavaScript scopes.

## Order and parallel work

```
0 → 1 → 2 → 3 → 4 → 5 → 6 → 8 → 9
                      │    └──→ 10
                      └→ 11 (in parallel with 6)
2 → 7 (any time after 2, before 10)
all → 12
```

With one person, the order is 0 to 12 as numbered. With two, the second person takes phase 7 after phase 2 and phase 11 after phase 5.

A public preview fits after phase 4: a browser editor with highlighting for 20 languages, search, multi-cursor editing, comment toggling and bracket features, without folding, wrapping, LSP and diff.

## Risks

- Tree-sitter on `wasm32-unknown-unknown` with on-demand grammars; the phase 2 spike settles it before any other syntax work.
- Grammar and query licenses in an MIT project; audited in phase 2.
- IME and input differences between browsers; they are found only by testing on real systems.
- Lazy wrapping and height estimation on huge files can make scrolling jump; this needs careful design in phase 5.
- Accessibility of a canvas renderer is worse than of the DOM by default and needs deliberate work in phase 6.
- Size budget: `regex`, tree-sitter and grammars grow the bundle; grammars load on demand and the size check in CI catches the rest.

## Later

- **Markdown rendering:** a preview pane and possibly in-place rendering (headings enlarged, markers hidden off the cursor line). The height map and text measurement from phase 5 are what it needs, so nothing in the plan blocks adding it after the release.
- Vim and Emacs emulation as keymap packages: modes, operators with motions and text objects, registers, dot repeat, macros for Vim; kill ring and marks for Emacs. Phase 3 prepares the dispatcher for it.
- Right-to-left text, mobile input.
- A Monaco API compatibility shim.
- Three-way merge editor on top of the diff editor.
