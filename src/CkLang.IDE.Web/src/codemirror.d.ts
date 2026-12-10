// The part of CodeMirror 5's API the page uses. vendor/codemirror-5.65.18/codemirror.js defines the global
// `CodeMirror` as a classic script, before the page's modules run.

interface CodeMirrorPosition {
  line: number;
  ch: number;
}

interface CodeMirrorRange {
  from: CodeMirrorPosition;
  to: CodeMirrorPosition;
}

/** A change of the text: what it replaced, from and to in the text before it, and the lines it put there. */
interface CodeMirrorChange {
  from: CodeMirrorPosition;
  to: CodeMirrorPosition;
  text: string[];
}

interface CodeMirrorMark {
  clear(): void;
  find(): CodeMirrorRange | undefined;
}

interface CodeMirrorMarkOptions {
  className: string;
  title?: string;
}

interface CodeMirrorBookmarkOptions {
  widget: HTMLElement;
  insertLeft: boolean;
}

interface CodeMirrorLineWidget {
  clear(): void;
  changed(): void;
}

interface CodeMirrorLineWidgetOptions {
  coverGutter: boolean;
  noHScroll: boolean;
}

interface CodeMirrorEditor {
  getValue(): string;
  setValue(text: string): void;
  clearHistory(): void;
  focus(): void;
  getCursor(): CodeMirrorPosition;
  setCursor(position: CodeMirrorPosition): void;
  getLine(line: number): string | undefined;
  posFromIndex(index: number): CodeMirrorPosition;
  markText(from: CodeMirrorPosition, to: CodeMirrorPosition, options: CodeMirrorMarkOptions): CodeMirrorMark;
  setBookmark(position: CodeMirrorPosition, options: CodeMirrorBookmarkOptions): CodeMirrorMark;
  addLineWidget(line: number, node: HTMLElement, options: CodeMirrorLineWidgetOptions): CodeMirrorLineWidget;
  scrollIntoView(position: CodeMirrorPosition, margin: number): void;
  getWrapperElement(): HTMLElement;
  operation(work: () => void): void;
  changeGeneration(): number;
  isClean(generation: number): boolean;
  setOption(name: "readOnly", value: boolean): void;
  on(event: "changes", handler: (editor: CodeMirrorEditor, changes: CodeMirrorChange[]) => void): void;
  on(event: "cursorActivity", handler: () => void): void;
}

interface CodeMirrorOptions {
  value: string;
  lineNumbers: boolean;
  indentUnit: number;
  readOnly: boolean;
  extraKeys: Record<string, () => void>;
}

declare function CodeMirror(host: HTMLElement, options: CodeMirrorOptions): CodeMirrorEditor;
