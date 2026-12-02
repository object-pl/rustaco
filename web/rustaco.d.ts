// Type definitions for the Rustaco editor's JavaScript API (rustaco.js).
// Offsets are char positions (Unicode scalar values) from the start of the text.
// The API is what rustaco.d.ts, lsp.d.ts and diff.d.ts declare, nothing else. Exports and
// fields reachable at run time but not declared here (`lspSession`, an editor's `core`,
// `features` and `suggest`, a model's `core` and `syntax`) are internal and change without
// notice, also between minor versions.

/** A VS Code colour theme: the parsed JSON of a `*-color-theme.json` file. */
export interface VsCodeTheme {
  type?: 'dark' | 'light' | 'hc' | 'hcDark' | 'hcLight';
  colors?: Record<string, string>;
  tokenColors?: Array<{
    scope?: string | string[];
    settings?: { foreground?: string; fontStyle?: string };
  }>;
}

/** Sets the theme of every editor on the page. */
export function setTheme(theme: 'dark' | 'light' | 'high-contrast' | VsCodeTheme): Promise<void>;

/** Creates a text model that several editors can show. `language` is an id such as `"rust"`. */
export function createModel(value?: string, language?: string): Promise<RustacoModel>;

/** Creates an editor in `container`. */
export function createEditor(container: HTMLElement, options?: EditorOptions): Promise<RustacoEditor>;

/** Language id for a file name and its first line, or `""`. */
export function detectLanguage(path: string, firstLine?: string): Promise<string>;

/** What `onDid...` methods return: call it, or call `dispose()`, to remove the listener. */
export type Subscription = (() => void) & Disposable;

/** A language module that could not be loaded. */
export interface LanguageLoadFailure {
  /** Id of the module (a pack such as `"rust"` or `"wgsl"`), shared by the languages it serves. */
  pack: string;
  /** Address of the module's `.wasm` file as the page resolves it (a bundler rewrites it). */
  url: string;
  error: unknown;
}

/**
 * Calls `fn` when a language module cannot be loaded: the file is missing or answers 404, a
 * CSP or the network blocks it, or the pack is not part of the build. The failure is also
 * logged with `console.warn` (module id and URL), and the `setLanguage` call that needed the
 * module resolves to `false`; so does `editor.ready` for the editor's initial language.
 * Text of that language stays unhighlighted. Reported once per module and page.
 */
export function onDidFailLoadLanguage(fn: (failure: LanguageLoadFailure) => void): Subscription;

/** A range of char offsets. */
export interface Range {
  start: number;
  end: number;
}

/**
 * Passed last to every provider method; cancelled when the editor no longer wants the
 * answer (the caret moved, a newer request of the same kind started). A provider may stop
 * work then; whatever it returns afterwards is ignored.
 */
export interface CancellationToken {
  readonly isCancellationRequested: boolean;
  onCancellationRequested(listener: () => void): Disposable;
}

export class CancellationTokenSource {
  readonly token: CancellationToken;
  cancel(): void;
}

/** Provider registration, named as in Monaco; see `languages.js` for each provider's shape. */
export const languages: {
  registerCompletionItemProvider(languageId: string, provider: CompletionProvider): Disposable;
  registerHoverProvider(languageId: string, provider: { provideHover(model: RustacoModel, offset: number, token: CancellationToken): Awaitable<{ contents: string | string[]; range?: Range } | null> }): Disposable;
  registerSignatureHelpProvider(languageId: string, provider: {
    signatureHelpTriggerCharacters?: string[];
    provideSignatureHelp(model: RustacoModel, offset: number, context: { explicit: boolean }, token: CancellationToken): Awaitable<{ signatures: Array<{ label: string; documentation?: string; parameters: Array<{ label: string; documentation?: string }> }>; activeSignature?: number; activeParameter?: number } | null>;
  }): Disposable;
  registerDefinitionProvider(languageId: string, provider: { provideDefinition(model: RustacoModel, offset: number, token: CancellationToken): Awaitable<Range | { range: Range } | Array<Range | { range: Range }> | null> }): Disposable;
  registerReferenceProvider(languageId: string, provider: { provideReferences(model: RustacoModel, offset: number, context: { includeDeclaration: boolean }, token: CancellationToken): Awaitable<Array<Range | { range: Range }> | null> }): Disposable;
  registerRenameProvider(languageId: string, provider: {
    resolveRenameLocation?(model: RustacoModel, offset: number, token: CancellationToken): Awaitable<{ range: Range; text: string } | { rejectReason: string } | null>;
    provideRenameEdits(model: RustacoModel, offset: number, newName: string, token: CancellationToken): Awaitable<TextEdit[]>;
  }): Disposable;
  registerDocumentFormattingEditProvider(languageId: string, provider: { provideDocumentFormattingEdits(model: RustacoModel, options: { tabSize: number; insertSpaces: boolean }, token: CancellationToken): Awaitable<TextEdit[]> }): Disposable;
  registerCodeActionProvider(languageId: string, provider: { provideCodeActions(model: RustacoModel, range: Range, token: CancellationToken): Awaitable<Array<{ title: string; edits?: TextEdit[]; command?: (editor: RustacoEditor) => void }>> }): Disposable;
  registerDocumentHighlightProvider(languageId: string, provider: { provideDocumentHighlights(model: RustacoModel, offset: number, token: CancellationToken): Awaitable<Range[] | null> }): Disposable;
  registerFoldingRangeProvider(languageId: string, provider: { provideFoldingRanges(model: RustacoModel): Awaitable<Array<{ start: number; end: number }>> }): Disposable;
  registerSelectionRangeProvider(languageId: string, provider: { provideSelectionRanges(model: RustacoModel, offset: number): Awaitable<Range[]> }): Disposable;
  registerDocumentSymbolProvider(languageId: string, provider: { provideDocumentSymbols(model: RustacoModel): Awaitable<DocumentSymbol[]> }): Disposable;
  registerCodeLensProvider(languageId: string, provider: { provideCodeLenses(model: RustacoModel, token: CancellationToken): Awaitable<Array<{ line: number; title: string; command?: (editor: RustacoEditor) => void }>> }): Disposable;
  registerDocumentSemanticTokensProvider(languageId: string, provider: { provideSemanticTokens(model: RustacoModel, token: CancellationToken): Awaitable<Array<{ start: number; end: number; style: string }>> }): Disposable;
  registerInlayHintsProvider(languageId: string, provider: { provideInlayHints(model: RustacoModel, range: Range, token: CancellationToken): Awaitable<Array<{ offset: number; label: string }>> }): Disposable;
  CompletionItemKind: Record<string, number>;
  SymbolKind: Record<string, number>;
};

export type Awaitable<T> = T | Promise<T>;
export interface Disposable { dispose(): void }
export interface TextEdit { range: Range; text: string }

export interface CompletionItem {
  label: string;
  kind?: number;
  detail?: string;
  documentation?: string;
  /** Text to insert; the label when absent. */
  insertText?: string;
  /** `insertText` is a snippet in VS Code's syntax. */
  isSnippet?: boolean;
  sortText?: string;
  filterText?: string;
  /** What the item replaces; the word before the caret when absent. */
  range?: Range;
}

export interface CompletionProvider {
  triggerCharacters?: string[];
  provideCompletionItems(model: RustacoModel, offset: number, context: { triggerKind: 'invoke' | 'character' | 'automatic'; triggerCharacter: string | null }, token: CancellationToken): Awaitable<CompletionItem[] | { suggestions: CompletionItem[] }>;
}

export interface DocumentSymbol {
  name: string;
  kind: number;
  range: Range;
  selectionRange?: Range;
  detail?: string;
  children?: DocumentSymbol[];
}

/** Ids of every language the editor knows. */
export function knownLanguages(): Promise<string[]>;

/**
 * Whether models created from now on parse and search in a Web Worker (the default where
 * workers are available) or on the main thread in time slices.
 */
export function setWorkersEnabled(on: boolean): void;

/**
 * Whether the language modules also act as providers (on by default): completion from the
 * grammar's keywords and the file's names, definition, references and rename within the
 * file; for Mermaid, completion of diagram types, directions, shapes and node ids. Affects
 * languages opened afterwards.
 */
export function setLanguageServicesEnabled(on: boolean): void;

export interface DecorationTypeOptions {
  /** CSS colour behind the decorated text, or behind whole lines with `wholeLine`. */
  background?: string;
  underline?: 'solid' | 'wavy' | 'dotted';
  underlineColor?: string;
  wholeLine?: boolean;
  /** CSS colour of a bar beside the line numbers. */
  gutter?: string;
  /** CSS colour of a mark on the scrollbar. */
  overviewRuler?: string;
}

/** Defines how a kind of decoration draws; the result goes into `Decoration.type`. */
export function defineDecorationType(options?: DecorationTypeOptions): Promise<number>;

/** Marker severities, numbered as in Monaco. */
export const MarkerSeverity: { readonly Hint: 1; readonly Info: 2; readonly Warning: 4; readonly Error: 8 };
export type MarkerSeverityValue = 1 | 2 | 4 | 8;

/** A problem to show in the text: a squiggle under `range` and a hover with `message`. */
export interface Marker {
  severity: MarkerSeverityValue;
  message: string;
  /** Char offsets. An empty range covers the char at `start`. */
  range: Range;
  /** Where the problem comes from, such as `"eslint"`; shown after the message. */
  source?: string;
  /** The rule or error code; shown after the source in parentheses. */
  code?: string | number;
}

/** A marker as `getModelMarkers` returns it: with its owner and its range as it is now. */
export interface ModelMarker extends Marker {
  owner: string;
}

/**
 * Sets the markers `owner` shows in `model`, replacing that owner's earlier ones; an empty
 * list removes them. Like Monaco's `editor.setModelMarkers(model, owner, markers)`, with char
 * offsets instead of line and column (`model.offsetAt({ line, column })` converts).
 *
 * Markers draw in every editor of the model, in the style of the LSP client's diagnostics
 * (wavy red for errors, wavy yellow for warnings, dotted blue and grey for info and hints),
 * join the hover next to a hover provider's text, and are the stops of
 * `editor.action.marker.next` and `editor.action.marker.prev` (F8, Shift+F8). Markers of
 * different owners coexist, and markers move with edits until their owner sets them again.
 * The LSP client's diagnostics are markers of the owner `lsp:<languageId>`. Resolves when the
 * squiggles are drawn.
 */
export function setModelMarkers(model: RustacoModel, owner: string, markers: Marker[]): Promise<void>;

/** The markers of `model` in order of position; with `owner`, only that owner's. */
export function getModelMarkers(model: RustacoModel, owner?: string): ModelMarker[];

export interface Decoration {
  start: number;
  end: number;
  type: number;
}

/** Decorations replaced together. They move with edits and show in every editor of the model. */
export interface DecorationsCollection {
  set(decorations: Decoration[]): void;
  clear(): void;
  /** The ranges now, in order of position, moved by the edits since `set`. */
  getRanges(): Range[];
}

export class RustacoModel {
  /**
   * Frees the model and its side in the worker; a language module still loading is dropped
   * when it arrives. Calling it again does nothing, and afterwards every other method does
   * nothing. Dispose the editors that show the model first. A model passed to `createModel`
   * stays yours to dispose; the model of an editor made from `value` is disposed with the editor.
   */
  dispose(): void;
  getValue(): string;
  setValue(text: string): void;
  /**
   * Sets the language by id (`""` turns highlighting off); loads its module on first use.
   * Resolves to `false` when the id is unknown or the module failed to load (see
   * `onDidFailLoadLanguage`), `true` otherwise.
   */
  setLanguage(id: string): Promise<boolean>;
  getLanguage(): string;
  getTextRange(start: number, end: number): string;
  positionAt(offset: number): { line: number; column: number };
  offsetAt(position: { line: number; column: number }): number;
  getLineCount(): number;
  getLineContent(line: number): string;
  /** Moves this model's language module into the worker or back to the main thread. */
  setWorkerEnabled(on: boolean): Promise<boolean>;
  createDecorationsCollection(decorations?: Decoration[]): DecorationsCollection;
  /** `setModelMarkers(this, owner, markers)`. */
  setMarkers(owner: string, markers: Marker[]): Promise<void>;
  /** `getModelMarkers(this, owner)`. */
  getMarkers(owner?: string): ModelMarker[];
  /** Calls `fn` after every text change; returns a function that removes the listener. */
  onDidChangeContent(fn: () => void): Subscription;
}

export interface EditorOptions extends ViewOptions {
  /** Initial text of a new model; ignored with `model`. */
  value?: string;
  language?: string;
  /** Show an existing model, for example in a split view. */
  model?: RustacoModel;
  keymap?: 'default' | 'jetbrains';
  /** Label screen readers announce for the editor. */
  ariaLabel?: string;
  /**
   * What draws the text: `"webgl"` (the default; glyphs from an atlas texture, one draw
   * call per frame) or `"canvas"` (the 2D canvas). Without WebGL2, or when the browser drops
   * the WebGL context, the editor draws on the canvas.
   */
  textLayer?: 'webgl' | 'canvas';
}

export interface ViewOptions {
  /**
   * CSS font family; changing it later through `setOptions` re-measures the text. Text sits
   * on a grid of equal cells, so only monospace fonts line up.
   */
  fontFamily?: string;
  /** Font size in CSS pixels; the line height is one and a half times it. */
  fontSize?: number;
  /** Columns of vertical rulers. */
  rulers?: number[];
  renderWhitespace?: 'none' | 'all';
  /** Indentation guides. */
  guides?: boolean;
  occurrencesHighlight?: boolean;
  /**
   * `"line"` (the default) fills the line with the caret; `"none"` does not, which suits a
   * read-only viewer.
   */
  renderLineHighlight?: 'none' | 'line';
  bracketPairColorization?: boolean;
  wordWrap?: 'off' | 'on';
  minimap?: { enabled: boolean };
  stickyScroll?: { enabled: boolean; maxLineCount?: number };
  /** Open the completion list while typing a word (default true). */
  quickSuggestions?: boolean;
  /** Longest paste accepted, in UTF-16 units (default 50,000,000); longer ones are refused. */
  maxPasteLength?: number;
  /**
   * The user cannot change the text: typing, pasting, cutting, dropping, undo, redo, edit
   * commands, snippets, completion and rename do nothing. Selection, copying, find,
   * navigation and providers such as hover still work. `setValue` still
   * changes the text, and other editors on the same model are not affected. Default false.
   */
  readOnly?: boolean;
}

export interface Selection {
  anchor: number;
  head: number;
}

export interface Keybinding {
  /** Keys as VS Code writes them: `"ctrl+k ctrl+c"`, `"shift+alt+down"`. */
  key: string;
  /** A command id; a leading `-` removes the binding. */
  command: string;
  when?: string;
}

export interface FindOptions {
  regex?: boolean;
  caseSensitive?: boolean;
  wholeWord?: boolean;
}

export interface ViewZone {
  /** 0-based line the zone follows; -1 for above the first line. */
  afterLine: number;
  height: number;
  domNode: HTMLElement;
}

export interface ContentWidget {
  domNode: HTMLElement;
  /** Char offset the widget stays next to. */
  position: number;
  preference?: 'above' | 'below';
}

export interface OverlayWidget {
  domNode: HTMLElement;
  position?: 'top-right' | 'bottom-right' | 'top-center';
}

export class RustacoEditor {
  getModel(): RustacoModel;
  getValue(): string;
  setValue(text: string): void;
  focus(): void;
  setOptions(options: ViewOptions): void;
  setKeymap(preset: 'default' | 'jetbrains'): void;
  addKeybindings(bindings: Keybinding[]): void;
  /** Runs a command by id (`editor.action.commentLine`, `cursorWordLeft`, ...). */
  runCommand(id: string): boolean;

  /** Selections, the primary one first. */
  getSelections(): Selection[];
  setSelections(selections: Selection[]): void;
  getScrollTop(): number;
  setScrollTop(top: number): void;

  /** Highlights every match; returns the count, or -1 for an invalid regular expression. */
  find(pattern: string, options?: FindOptions): number;
  /** Like `find`, with the search in the worker; resolves to the count (-1: invalid pattern). */
  findAsync(pattern: string, options?: FindOptions): Promise<number>;
  findNext(): boolean;
  findPrevious(): boolean;
  /** Replaces the selected match and selects the next. `$1` refers to regex groups. */
  replace(replacement: string): boolean;
  replaceAll(replacement: string): number;
  selectAllMatches(): number;
  clearFind(): void;

  /** Inserts a snippet in VS Code's syntax at every cursor and selects its first tab stop. */
  insertSnippet(source: string): void;
  /** Opens the completion list, as Ctrl+Space does. */
  triggerSuggest(): Promise<void>;
  /** Symbols from a provider, else from the syntax tree. */
  getDocumentSymbols(): Promise<DocumentSymbol[]>;
  /** Called with the length of a paste refused for exceeding `maxPasteLength`. */
  onDidRefusePaste(fn: (length: number) => void): Subscription;
  /** Called when go to definition lands in another model; the host opens it. */
  onOpenLocation?: (location: { model: RustacoModel; range: Range }) => void;

  /** Recomputes the foldable regions now instead of after the typing pause. */
  refreshFolding(): void;

  addViewZone(zone: ViewZone): number;
  removeViewZone(id: number): void;
  addContentWidget(widget: ContentWidget): void;
  layoutContentWidget(widget: ContentWidget): void;
  removeContentWidget(widget: ContentWidget): void;
  addOverlayWidget(widget: OverlayWidget): void;
  removeOverlayWidget(widget: OverlayWidget): void;

  /** Calls `fn` after every text change, from this or any other editor on the model. */
  onDidChangeContent(fn: () => void): Subscription;
  /** Calls `fn(scrollTop)` after a frame in which the vertical scroll position changed. */
  onDidScrollChange(fn: (scrollTop: number) => void): Subscription;
  /**
   * Adds a command: `id` runs `handler`, from `runCommand(id)` and from `keybinding` (VS
   * Code's format, e.g. `'alt+f5'`) when given.
   */
  addCommand(id: string, handler: (editor: RustacoEditor) => void, keybinding?: string): Disposable;
  /**
   * Detaches the editor from its model, removes its DOM and cancels everything it started:
   * the animation frame, its timers, the resize observer, the listeners on its canvas,
   * textarea and `window`, and the hover, completion and code lens requests still waiting
   * (their answers are dropped). A model made for the editor from `value` is disposed with it.
   * Calling it again does nothing. Afterwards every other method does nothing too (it returns
   * `undefined`, or a promise of `undefined`), except `getModel` and the `onDid...` subscriptions.
   */
  dispose(): void;
  /** The editor drawn now, without the caret, as one canvas at device resolution (for tests and screenshots). */
  snapshot(): HTMLCanvasElement;
}
