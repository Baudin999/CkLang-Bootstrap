import type { Diagnostic, Place, Reason } from "./api.js";
import { explanation } from "./book.js";
import { el, words } from "./dom.js";
import { kindClass, kindLabel } from "./kind.js";

/** One diagnostic of the open file as the editor shows it. */
interface Shown {
  diagnostic: Diagnostic;
  /** The wavy mark over its place, which moves with the edits. */
  mark: CodeMirrorMark;
  /** Its terse line under the line it ends on. */
  widget: CodeMirrorLineWidget;
  /** The reasons it rests on that no place of the open file states, while it is the one shown. */
  why: HTMLElement;
  /** Its help or the book's explanation of its code, one at a time, when asked. */
  more: HTMLElement;
  /** What `more` holds now. */
  showing: "help" | "book" | null;
}

/**
 * The last save's diagnostics in the open file, inline: each marked where it lies, and its terse line under the line
 * it ends on, with its code, which opens the book's explanation, and its help one click away. The diagnostic the cursor
 * stands in, or the one last clicked, shows its reasoning: each reason the open file states is marked there and worded
 * beside its line, and each other one in the diagnostic's own line. Every mark moves with the edits, and once the text
 * changes the marks show they are from the last save.
 */
export class Inline {
  private shown: Shown[] = [];
  private active: Shown | null = null;
  private reasons: CodeMirrorMark[] = [];

  constructor(
    private readonly editor: CodeMirrorEditor,
    private readonly open: (place: Place) => void,
  ) {}

  /** Shows in the editor each of `diagnostics` that lies in the file at `path`, now open. */
  show(diagnostics: Diagnostic[], path: string | null): void {
    this.editor.operation(() => {
      this.clear();
      for (const diagnostic of diagnostics) {
        const at = diagnostic.at;
        if (at === null || at.file === null || at.file !== path) {
          continue;
        }

        this.shown.push(this.mark(diagnostic, at));
      }
    });
  }

  /** Where `diagnostic` lies now, its mark moved by the edits since the save; null when it is not shown or its text is gone. */
  where(diagnostic: Diagnostic): CodeMirrorPosition | null {
    const shown = this.shown.find(each => each.diagnostic === diagnostic);
    if (shown === undefined) {
      return null;
    }

    const range = shown.mark.find();
    if (range === undefined) {
      return null;
    }

    return range.from;
  }

  /** The cursor stands at `position`: the first diagnostic whose place holds its line shows its reasoning. */
  cursorAt(position: CodeMirrorPosition): void {
    for (const shown of this.shown) {
      const range = shown.mark.find();
      if (range === undefined) {
        continue;
      }

      if (position.line >= range.from.line && position.line <= range.to.line) {
        this.reason(shown);
        return;
      }
    }
  }

  /** Shows the reasoning of `diagnostic`, when the open file holds it. */
  activate(diagnostic: Diagnostic): void {
    const shown = this.shown.find(each => each.diagnostic === diagnostic);
    if (shown !== undefined) {
      this.reason(shown);
    }
  }

  /** Whether the text has changed since the save whose diagnostics these are. */
  stale(changed: boolean): void {
    this.editor.getWrapperElement().classList.toggle("ck-stale", changed);
  }

  private mark(diagnostic: Diagnostic, at: Place): Shown {
    const kind = kindClass(diagnostic.kind);
    const mark = this.editor.markText(...span(at), { className: `ck-mark ck-${kind}-mark` });
    const code = el("button", "code", diagnostic.code);
    code.title = "What the book says of this code";
    const message = el("span", "message", ...words(diagnostic.message));
    const head = el("div", "head", el("span", "kind", kindLabel(diagnostic.kind)), code, message, el("span", "since", "from the last save"));
    const why = el("ul", "why");
    const more = el("div", "more");
    const node = el("div", `ck-inline ${kind}`, head, why, more);
    const widget = this.editor.addLineWidget(at.endLine - 1, node, { coverGutter: false, noHScroll: true });
    const shown: Shown = { diagnostic, mark, widget, why, more, showing: null };
    if (diagnostic.help.length > 0) {
      const help = el("button", "toggle", diagnostic.kind === "Compiler" ? "stack trace" : "help");
      help.addEventListener("click", () => this.toggle(shown, "help"));
      head.append(help);
    }

    code.addEventListener("click", () => this.toggle(shown, "book"));
    head.addEventListener("click", () => this.reason(shown));
    return shown;
  }

  /** Shows or hides the help of `shown`, or the book's explanation of its code. */
  private toggle(shown: Shown, what: "help" | "book"): void {
    if (shown.showing === what) {
      shown.showing = null;
      shown.more.replaceChildren();
      shown.widget.changed();
      return;
    }

    shown.showing = what;
    if (what === "help") {
      shown.more.replaceChildren(el("pre", "help", shown.diagnostic.help));
      shown.widget.changed();
      return;
    }

    shown.more.replaceChildren(el("p", "note", "Reading the book..."));
    shown.widget.changed();
    void explanation(shown.diagnostic.code).then(book => {
      if (shown.showing !== "book") {
        return;
      }

      shown.more.replaceChildren(book);
      shown.widget.changed();
    });
  }

  /** Shows the reasoning of `shown` alone: each reason the open file states where it does, each other one under it. */
  private reason(shown: Shown): void {
    if (this.active === shown) {
      return;
    }

    this.editor.operation(() => {
      this.unreason();
      this.active = shown;
      const path = shown.diagnostic.at?.file ?? null;
      const elsewhere: HTMLElement[] = [];
      for (const reason of shown.diagnostic.reasons) {
        if (reason.at !== null && reason.at.file === path) {
          this.beside(reason, reason.at);
          continue;
        }

        elsewhere.push(this.listed(reason));
      }

      shown.why.replaceChildren(...elsewhere);
      shown.widget.changed();
    });
  }

  /** Marks where the open file states `reason` and words it at the end of that line, as the plex layout does. */
  private beside(reason: Reason, at: Place): void {
    this.reasons.push(this.editor.markText(...span(at), { className: "ck-reason-mark" }));
    const line = at.line - 1;
    const end = (this.editor.getLine(line) ?? "").length;
    const note = el("span", "ck-reason", ...words(reason.words));
    this.reasons.push(this.editor.setBookmark({ line, ch: end }, { widget: note, insertLeft: true }));
  }

  /** A reason no place of the open file states, in the diagnostic's own line: with its place in another file, which opens it. */
  private listed(reason: Reason): HTMLElement {
    const item = el("li", "", ...words(reason.words));
    const at = reason.at;
    if (at === null) {
      return item;
    }

    const place = el("button", "place", `${at.shown}:${at.line}:${at.column}`);
    if (at.file !== null) {
      place.addEventListener("click", () => this.open(at));
    }

    item.append(" ", place);
    return item;
  }

  private unreason(): void {
    for (const mark of this.reasons) {
      mark.clear();
    }

    this.reasons = [];
    if (this.active !== null) {
      this.active.why.replaceChildren();
      this.active.widget.changed();
      this.active = null;
    }
  }

  private clear(): void {
    this.unreason();
    for (const shown of this.shown) {
      shown.mark.clear();
      shown.widget.clear();
    }

    this.shown = [];
  }
}

/** Where `at` starts and ends in the editor, at least one character wide so its mark shows. */
function span(at: Place): [CodeMirrorPosition, CodeMirrorPosition] {
  const from = { line: at.line - 1, ch: at.column - 1 };
  const to = { line: at.endLine - 1, ch: at.endColumn - 1 };
  if (to.line === from.line && to.ch <= from.ch) {
    to.ch = from.ch + 1;
  }

  return [from, to];
}
