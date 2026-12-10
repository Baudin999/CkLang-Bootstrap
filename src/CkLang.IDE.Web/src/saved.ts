/** Whether `a` stands before `b` (negative), at it (zero) or after it (positive). */
function compare(a: CodeMirrorPosition, b: CodeMirrorPosition): number {
  if (a.line !== b.line) {
    return a.line - b.line;
  }

  return a.ch - b.ch;
}

/** Where the text `change` put in ends, in the text after it. */
function end(change: CodeMirrorChange): CodeMirrorPosition {
  const last = change.text[change.text.length - 1] ?? "";
  if (change.text.length <= 1) {
    return { line: change.from.line, ch: change.from.ch + last.length };
  }

  return { line: change.from.line + change.text.length - 1, ch: last.length };
}

/**
 * Where `position`, in the text after `change`, stood in the text before it; null when it stands in the text the change
 * put in, or just past it, which the text before never held.
 */
function before(position: CodeMirrorPosition, change: CodeMirrorChange): CodeMirrorPosition | null {
  if (compare(position, change.from) <= 0) {
    return position;
  }

  const after = end(change);
  if (compare(position, after) <= 0) {
    return null;
  }

  if (position.line === after.line) {
    return { line: change.to.line, ch: change.to.ch + position.ch - after.ch };
  }

  return { line: position.line - after.line + change.to.line, ch: position.ch };
}

/**
 * The open file's text as the last save left it, which every answer of the compile speaks of. It keeps each change
 * made since, so a place in the text as it stands maps back to its place in the saved text, as the marks of the
 * diagnostics move with the edits; a place in text the save never saw maps to none.
 */
export class SavedText {
  private changes: CodeMirrorChange[] = [];

  /** The editor holds the text as saved: no change is made since. */
  reset(): void {
    this.changes = [];
  }

  /** The text changed by `changes`, in the order the editor made them. */
  changed(changes: CodeMirrorChange[]): void {
    this.changes.push(...changes);
  }

  /** A mark of the text as it stands, which `saved` takes once the save of that text answers. */
  mark(): number {
    return this.changes.length;
  }

  /** The text as it stood at `mark` is saved: the changes made before it are the save's. */
  saved(mark: number): void {
    this.changes = this.changes.slice(mark);
  }

  /** Where `position` of the text as it stands lies in the saved text; null when it stands in text the save never saw. */
  place(position: CodeMirrorPosition): CodeMirrorPosition | null {
    let at = position;
    for (let index = this.changes.length - 1; index >= 0; index--) {
      const change = this.changes[index];
      if (change === undefined) {
        continue;
      }

      const was = before(at, change);
      if (was === null) {
        return null;
      }

      at = was;
    }

    return at;
  }
}
