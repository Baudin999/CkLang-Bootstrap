import type { Diagnostic } from "./api.js";
import { el } from "./dom.js";

/**
 * The diagnostics of the last save's compile, from its one sink: listed under the editor, each with what `ckc
 * --verbose` prints for it, and marked in the open file where each lies. A click on one opens its place.
 */
export class Problems {
  private diagnostics: Diagnostic[] = [];
  private marks: CodeMirrorMark[] = [];

  constructor(
    private readonly editor: CodeMirrorEditor,
    private readonly host: HTMLElement,
    private readonly open: (diagnostic: Diagnostic) => void,
  ) {}

  /** The diagnostics a save answered, shown over the file `path` that is open. */
  show(diagnostics: Diagnostic[], path: string | null): void {
    this.diagnostics = diagnostics;
    this.list();
    this.mark(path);
  }

  /** Marks in the editor each diagnostic of the file at `path`, now open. */
  mark(path: string | null): void {
    this.editor.operation(() => {
      for (const mark of this.marks) {
        mark.clear();
      }

      this.marks = [];
      for (const diagnostic of this.diagnostics) {
        if (diagnostic.file === null || diagnostic.file !== path) {
          continue;
        }

        const from = { line: diagnostic.line - 1, ch: diagnostic.column - 1 };
        const to = { line: diagnostic.endLine - 1, ch: diagnostic.endColumn - 1 };
        const className = diagnostic.kind === "Warning" ? "ck-warning-mark" : "ck-error-mark";
        this.marks.push(this.editor.markText(from, to, { className, title: `${diagnostic.code}: ${diagnostic.message}` }));
      }
    });
  }

  private list(): void {
    const items: HTMLElement[] = [];
    for (const diagnostic of this.diagnostics) {
      const item = el("li", diagnostic.kind === "Warning" ? "warning" : "error", el("pre", "", diagnostic.text));
      if (diagnostic.file !== null) {
        item.classList.add("placed");
        item.addEventListener("click", () => this.open(diagnostic));
      }

      items.push(item);
    }

    const title = this.diagnostics.length === 0 ? "The last save compiled clean" : `${this.diagnostics.length} from the last save`;
    this.host.replaceChildren(el("h2", "", title), el("ul", "", ...items));
  }
}
