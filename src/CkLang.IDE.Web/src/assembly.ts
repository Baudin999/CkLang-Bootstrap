import type { Assembly } from "./api.js";
import { el, words } from "./dom.js";

/** What the bar says where the cursor stands in text the last save never saw. */
const UNSEEN = "The cursor stands in text the last save never saw: save to see its assembly.";

/**
 * The assembly of the function the cursor names, on request: the text `ckc assembly` prints for it, from the binary the
 * last save's compile emits, found as the call stack finds its function. It is off until asked for, and while it is on
 * it follows the cursor. A function the compiler inlined has no text of its own, and the bar says so.
 */
export class AssemblyBar {
  private on = false;

  /** `asked` is called when the bar is turned on, to fetch the assembly where the cursor stands. */
  constructor(
    private readonly host: HTMLElement,
    private readonly asked: () => void,
  ) {
    this.off();
  }

  /** Whether the bar is on, and so asks for the assembly wherever the cursor rests. */
  get showing(): boolean {
    return this.on;
  }

  /** The answer for the place the cursor stands at; `dirty` when the editor holds text the last save did not compile. */
  show(assembly: Assembly, dirty: boolean): void {
    if (!this.on) {
      return;
    }

    const children: HTMLElement[] = [this.heading()];
    if (assembly.label.length > 0) {
      children.push(el("h3", "", assembly.label));
    }

    if (assembly.text.length === 0) {
      const notes = assembly.diagnostics.map(diagnostic => el("pre", "", `${diagnostic.code}: ${diagnostic.message}`));
      children.push(el("p", "note", assembly.note), ...notes);
      this.host.replaceChildren(...children);
      return;
    }

    if (dirty) {
      children.push(el("p", "note", "The editor holds changes the last save did not compile: save to see their assembly."));
    }

    children.push(el("pre", "asm", assembly.text));
    this.host.replaceChildren(...children);
  }

  /** The cursor stands in text the last save never saw, which the compile knows nothing of. */
  unseen(): void {
    if (!this.on) {
      return;
    }

    this.host.replaceChildren(this.heading(), el("p", "note", UNSEEN));
  }

  private off(): void {
    this.on = false;
    const note = el("p", "note", ...words("Show the x86 assembly of the function the cursor names, as `ckc assembly` prints it."));
    this.host.replaceChildren(this.heading(), note);
  }

  /** The bar's heading, with the button that turns it on or off. */
  private heading(): HTMLElement {
    const toggle = el("button", "toggle", this.on ? "Hide" : "Show");
    toggle.addEventListener("click", () => {
      if (this.on) {
        this.off();
        return;
      }

      this.on = true;
      this.host.replaceChildren(this.heading(), el("p", "note", "Emitting..."));
      this.asked();
    });
    return el("h2", "", "Assembly ", toggle);
  }
}
