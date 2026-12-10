import { el } from "./dom.js";

/** The project's files as a tree of its folders, each file a button that opens it. */
export class FileTree {
  private buttons = new Map<string, HTMLElement>();

  constructor(
    private readonly host: HTMLElement,
    private readonly open: (path: string) => void,
  ) {}

  show(name: string, files: string[]): void {
    const root = el("ul", "tree");
    const folders = new Map<string, HTMLElement>([["", root]]);
    for (const path of files) {
      const parts = path.split("/");
      let parent = root;
      for (let depth = 1; depth < parts.length; depth++) {
        parent = this.folder(folders, parts.slice(0, depth).join("/"), parts[depth - 1] ?? "", parent);
      }

      const button = el("button", "file", parts[parts.length - 1] ?? path);
      button.title = path;
      button.addEventListener("click", () => this.open(path));
      this.buttons.set(path, button);
      parent.append(el("li", "", button));
    }

    this.host.replaceChildren(el("h2", "", name), root);
  }

  /** Marks the file at `path` as the one open. */
  select(path: string): void {
    for (const [file, button] of this.buttons) {
      button.classList.toggle("open", file === path);
    }
  }

  /** The list of the folder at `path`, made under `parent` the first time. */
  private folder(folders: Map<string, HTMLElement>, path: string, name: string, parent: HTMLElement): HTMLElement {
    const known = folders.get(path);
    if (known !== undefined) {
      return known;
    }

    const list = el("ul", "tree");
    parent.append(el("li", "folder", el("span", "", name), list));
    folders.set(path, list);
    return list;
  }
}
