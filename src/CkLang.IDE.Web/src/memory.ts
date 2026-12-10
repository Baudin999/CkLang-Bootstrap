import type { Memory, MemoryChain, MemoryEntry, MemorySlot } from "./api.js";
import { el } from "./dom.js";

/** What the bar says where the cursor stands in text the last save never saw. */
const UNSEEN = "The cursor stands in text the last save never saw: save to lay it out.";

/** One step of what the side bar shows: an entry, and the slot of the step before it that holds it. */
interface Step {
  entry: MemoryEntry;
  via: string | null;
}

/**
 * The side bar: what the cursor names, as the last save's compile laid it out, the same entries `ckc memory` prints:
 * the plex layout of a record or a data type, or a function's frame and its call stack. It draws each slot at the
 * offset and over the bytes the entry gives it, and each function of the call stack over the bytes the chain gives it,
 * and computes none; a slot that holds a record, a data type or a list steps into its entry.
 */
export class MemoryBar {
  private trail: Step[] = [];
  private types: Record<string, MemoryEntry> = {};
  private dirty = false;

  /** The entries declared at the place beside the first, as each instance of a generic record. */
  private others: MemoryEntry[] = [];

  constructor(private readonly host: HTMLElement) {}

  /** The answer for the place the cursor stands at; `dirty` when the editor holds text the last save did not compile. */
  show(memory: Memory, dirty: boolean): void {
    this.types = memory.types;
    this.dirty = dirty;
    this.others = memory.entries.slice(1);
    const first = memory.entries[0];
    if (first === undefined) {
      this.trail = [];
      const notes = memory.diagnostics.map(diagnostic => el("pre", "", `${diagnostic.code}: ${diagnostic.message}`));
      this.host.replaceChildren(el("h2", "", "Memory"), el("p", "note", memory.note), ...notes);
      return;
    }

    this.trail = [{ entry: first, via: null }];
    this.render();
  }

  /** The cursor stands in text the last save never saw, which the compile knows nothing of. */
  unseen(): void {
    this.trail = [];
    this.host.replaceChildren(el("h2", "", "Memory"), el("p", "note", UNSEEN));
  }

  private render(): void {
    const step = this.trail[this.trail.length - 1];
    if (step === undefined) {
      return;
    }

    const entry = step.entry;
    const slots = entry.parts.map(part => part.slot).filter((slot): slot is MemorySlot => slot !== null);
    const children: HTMLElement[] = [el("h2", "", "Memory")];
    if (this.trail.length > 1) {
      children.push(this.crumbs());
    }

    if (this.dirty) {
      children.push(el("p", "note", "The editor holds changes the last save did not compile: save to lay them out."));
    }

    children.push(
      el("h3", "", entry.label),
      el("p", "facts", `size ${entry.size} B, align ${entry.alignment}`),
      el("pre", "line", entry.text),
      this.strip(entry.size, slots.filter(slot => slot.inEntry && slot.kind !== "Variant")),
      this.table(slots),
    );
    if (entry.kind === "Frame") {
      children.push(...this.callStack(entry));
    }

    const declared = this.trail.length === 1 ? this.others : [];
    for (const other of declared) {
      children.push(el("p", "note", `Also declared here: ${other.label}, size ${other.size} B, align ${other.alignment}`));
    }

    this.host.replaceChildren(...children);
  }

  /**
   * The call stack of the function whose frame `entry` lays out: the deepest chain of calls down from a call of it, each
   * function over the bytes its frames take on it, in the order the chain reaches them.
   */
  private callStack(entry: MemoryEntry): HTMLElement[] {
    const heading = el("h3", "", "Call stack");
    const calls = entry.calls;
    if (calls === null) {
      return [heading, el("p", "note", "A lambda that reenters a recursion: its calls count in the call stack of that recursion's run.")];
    }

    const reaches = calls.functions.map(fn => fn.label).join(" > ");
    return [
      heading,
      el("p", "facts", `${calls.bytes} B, the deepest chain of calls down from a call of ${entry.label}: ${reaches}`),
      this.chain(calls),
      this.chainTable(calls),
    ];
  }

  /** The chain's bytes in one row to scale: each function over the bytes its frames take. */
  private chain(calls: MemoryChain): HTMLElement {
    const strip = el("div", "strip");
    for (const fn of calls.functions) {
      strip.append(this.segment("k-Call", fn.label, fn.bytes, calls.bytes, `${fn.text}: ${fn.bytes} B`));
    }

    return strip;
  }

  private chainTable(calls: MemoryChain): HTMLElement {
    const head = el("tr", "", el("th", "", "function"), el("th", "num", "a call"), el("th", "num", "frames"), el("th", "num", "on the chain"));
    const rows: HTMLElement[] = [head];
    for (const fn of calls.functions) {
      const row = el("tr", "", el("td", "", fn.label), el("td", "num", `${fn.stackBytes} B`), el("td", "num", String(fn.frames)), el("td", "num", `${fn.bytes} B`));
      rows.push(row);
    }

    return el("table", "", ...rows);
  }

  /** The way back from a type stepped into, each step a link. */
  private crumbs(): HTMLElement {
    const crumbs = el("div", "crumbs");
    this.trail.forEach((step, depth) => {
      const label = step.via === null ? step.entry.label : `${step.via}: ${step.entry.label}`;
      if (depth === this.trail.length - 1) {
        crumbs.append(el("span", "", label));
        return;
      }

      const link = el("a", "", label);
      link.addEventListener("click", () => {
        this.trail = this.trail.slice(0, depth + 1);
        this.render();
      });
      crumbs.append(link, " / ");
    });
    return crumbs;
  }

  /** The entry's bytes in one row to scale: each slot over the bytes it takes, and each byte no slot takes as padding. */
  private strip(size: number, slots: MemorySlot[]): HTMLElement {
    const strip = el("div", "strip");
    if (size === 0) {
      strip.append(el("span", "pad", "takes no bytes"));
      return strip;
    }

    const ordered = [...slots].sort((a, b) => a.offset - b.offset);
    let at = 0;
    for (const slot of ordered) {
      if (slot.offset > at) {
        strip.append(this.segment("pad", "", slot.offset - at, size, `padding @${at}`));
      }

      strip.append(this.segment(`k-${slot.kind}`, slot.name, slot.size, size, `${slot.name} ${slot.type} @${slot.offset}, ${slot.size} B`));
      at = Math.max(at, slot.offset + slot.size);
    }

    if (at < size) {
      strip.append(this.segment("pad", "", size - at, size, `padding @${at}`));
    }

    return strip;
  }

  private segment(className: string, label: string, bytes: number, size: number, title: string): HTMLElement {
    const segment = el("span", className, label);
    segment.style.flexGrow = String(bytes / size);
    segment.title = title;
    return segment;
  }

  private table(slots: MemorySlot[]): HTMLElement {
    const head = el("tr", "", el("th", "", "slot"), el("th", "", "type"), el("th", "num", "offset"), el("th", "num", "size"));
    const rows: HTMLElement[] = [head];
    for (const slot of slots) {
      const where = slot.inEntry ? `@${slot.offset}` : slot.kind;
      const row = el("tr", "", el("td", "", slot.name), el("td", "", slot.type), el("td", "num", where), el("td", "num", `${slot.size} B`));
      const held = slot.holds === null ? undefined : this.types[String(slot.holds.index)];
      if (held !== undefined) {
        row.classList.add("step");
        row.title = `step into ${held.label}`;
        row.addEventListener("click", () => {
          this.trail.push({ entry: held, via: slot.name });
          this.render();
        });
      }

      rows.push(row);
    }

    return el("table", "", ...rows);
  }
}
