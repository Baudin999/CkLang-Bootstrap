import type { Diagnostic, DiagnosticKind } from "./api.js";
import { el, words } from "./dom.js";
import { kindClass, kindLabel } from "./kind.js";

/** The heading of the diagnostics with no place in a source file, as a linker's. */
const PLACELESS = "No place in a file";

/**
 * The diagnostics of the last save's compile, from its one sink, listed under the editor: grouped by the file each lies
 * in, by its path in the project or as the compiler shows one outside it, in the order the sink gives them, each
 * telling a refusal of the program, a warning and a defect of the compiler apart. A click on one opens its place. Once
 * the text changes, the list says it is from the last save.
 */
export class Problems {
  private diagnostics: Diagnostic[] = [];
  private changed = false;

  constructor(
    private readonly host: HTMLElement,
    private readonly open: (diagnostic: Diagnostic) => void,
  ) {}

  /** The diagnostics a save answered. */
  show(diagnostics: Diagnostic[]): void {
    this.diagnostics = diagnostics;
    this.changed = false;
    this.list();
  }

  /** Whether the text has changed since the save whose diagnostics these are. */
  stale(changed: boolean): void {
    if (changed === this.changed) {
      return;
    }

    this.changed = changed;
    this.list();
  }

  private list(): void {
    const groups = new Map<string, Diagnostic[]>();
    for (const diagnostic of this.diagnostics) {
      const file = diagnostic.at?.file ?? diagnostic.at?.shown ?? PLACELESS;
      const group = groups.get(file) ?? [];
      group.push(diagnostic);
      groups.set(file, group);
    }

    const sections: HTMLElement[] = [];
    for (const [file, group] of groups) {
      sections.push(el("h3", "", file, el("span", "counts", counts(group))), el("ul", "", ...group.map(diagnostic => this.item(diagnostic))));
    }

    this.host.classList.toggle("stale", this.changed);
    this.host.replaceChildren(el("h2", "", this.title()), ...sections);
  }

  private title(): string {
    if (this.diagnostics.length === 0) {
      return "The last save compiled clean";
    }

    const since = this.changed ? ", and the text has changed since" : "";
    return `${counts(this.diagnostics)} from the last save${since}`;
  }

  private item(diagnostic: Diagnostic): HTMLElement {
    const at = diagnostic.at;
    const place = at === null ? "" : `${at.line}:${at.column}`;
    const item = el("li", kindClass(diagnostic.kind),
      el("span", "place", place),
      el("span", "kind", kindLabel(diagnostic.kind)),
      el("span", "code", diagnostic.code),
      el("span", "message", ...words(diagnostic.message)));
    if (at !== null && at.file !== null) {
      item.classList.add("placed");
      item.addEventListener("click", () => this.open(diagnostic));
    }

    return item;
  }
}

/** How many of `diagnostics` are of each kind, as `2 errors, 1 warning`. */
function counts(diagnostics: Diagnostic[]): string {
  const kinds: DiagnosticKind[] = ["Program", "Warning", "Compiler"];
  const parts: string[] = [];
  for (const kind of kinds) {
    const count = diagnostics.filter(diagnostic => diagnostic.kind === kind).length;
    if (count === 0) {
      continue;
    }

    const label = kindLabel(kind);
    parts.push(count === 1 ? `1 ${label}` : `${count} ${label}s`);
  }

  return parts.join(", ");
}
