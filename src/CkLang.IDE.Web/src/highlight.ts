import { lex, type Lexed } from "./api.js";

/**
 * Colours the editor by the compiler's own lexer. On every edit the text goes to the lexer alone, never the full
 * compile, one request at a time: an edit made while one runs sends the newest text once it answers, and an answer to
 * text that has changed since is dropped. While the lexer refuses the text, as inside a string not yet closed, the
 * marks it gave last stay, and move with the edits.
 */
export class Highlighter {
  private marks: CodeMirrorMark[] = [];
  private running = false;
  private stale = false;

  constructor(
    private readonly editor: CodeMirrorEditor,
    private readonly path: () => string | null,
    private readonly lexed: (answer: Lexed) => void,
  ) {}

  /** The text changed: lex it now, or once the request that runs answers. */
  edited(): void {
    if (this.running) {
      this.stale = true;
      return;
    }

    void this.run();
  }

  /** A new file is open: none of the marks of the last one stays, and the answer of a request that runs is dropped. */
  reset(): void {
    this.clear();
    this.stale = this.running;
  }

  private async run(): Promise<void> {
    const path = this.path();
    if (path === null) {
      return;
    }

    this.running = true;
    this.stale = false;
    const text = this.editor.getValue();
    try {
      const answer = await lex(path, text);
      if (!this.stale) {
        this.apply(answer);
      }
    } finally {
      this.running = false;
    }

    if (this.stale) {
      void this.run();
    }
  }

  private apply(answer: Lexed): void {
    this.lexed(answer);
    if (answer.refused) {
      return;
    }

    this.editor.operation(() => {
      this.clear();
      const spans = answer.highlights;
      for (let at = 0; at + 2 < spans.length; at += 3) {
        const start = spans[at] ?? 0;
        const end = spans[at + 1] ?? 0;
        const name = answer.classes[spans[at + 2] ?? 0] ?? "";
        const from = this.editor.posFromIndex(start);
        const to = this.editor.posFromIndex(end);
        this.marks.push(this.editor.markText(from, to, { className: `ck-${name.toLowerCase()}` }));
      }
    });
  }

  private clear(): void {
    for (const mark of this.marks) {
      mark.clear();
    }

    this.marks = [];
  }
}
