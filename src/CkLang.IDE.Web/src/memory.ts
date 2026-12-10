import type { Memory, MemoryEntry, MemorySlot } from "./api.js";
import { el } from "./dom.js";

/** One step of what the side bar shows: an entry, and the slot of the step before it that holds it. */
interface Step {
  entry: MemoryEntry;
  via: string | null;
}

/**
 * The side bar: the plex layout of the record or data type declared where the cursor stands, as the last save's
 * compile laid it out, the same entries `ckc memory` prints. It draws each slot at the offset and over the bytes the
 * entry gives it, and computes none; a slot that holds a record, a data type or a list steps into its entry.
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
    const declared = this.trail.length === 1 ? this.others : [];
    for (const other of declared) {
      children.push(el("p", "note", `Also declared here: ${other.label}, size ${other.size} B, align ${other.alignment}`));
    }

    this.host.replaceChildren(...children);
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
