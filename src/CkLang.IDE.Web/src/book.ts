import { explain, type Explanation } from "./api.js";
import { el, words } from "./dom.js";

// What the book's appendix of diagnostics says of a code, as the page shows it beside a diagnostic. The book is the
// one explanation; the page renders its markdown plainly and words nothing of its own.

const FENCE = "```";

/** A markdown link, `[words](target)`, which the page shows as its words. */
const LINK = /\[([^\]]+)\]\([^)]+\)/g;

const asked = new Map<string, Promise<Explanation | null>>();

/** The book's explanation of `code`, asked of the server once. */
export async function explanation(code: string): Promise<HTMLElement> {
  let answer = asked.get(code);
  if (answer === undefined) {
    answer = explain(code);
    asked.set(code, answer);
  }

  let explained: Explanation | null;
  try {
    explained = await answer;
  } catch (failed) {
    asked.delete(code);
    const why = failed instanceof Error ? failed.message : String(failed);
    return el("p", "note", `The page could not read the book's explanation of ${code}: ${why}`);
  }

  if (explained === null) {
    return el("p", "note", `The book's appendix of diagnostics says nothing of ${code}.`);
  }

  return render(explained);
}

function render(explained: Explanation): HTMLElement {
  const book = el("div", "book", el("p", "", ...words(plain(explained.meaning))));
  for (const section of explained.sections) {
    book.append(el("h3", "", section.title), ...blocks(section.markdown));
  }

  return book;
}

/** The paragraphs and fenced listings of `markdown`, a listing's first line naming its language and file. */
function blocks(markdown: string): HTMLElement[] {
  const shown: HTMLElement[] = [];
  let paragraph: string[] = [];
  let listing: string[] | null = null;
  for (const line of markdown.split("\n")) {
    if (line.startsWith(FENCE) && listing === null) {
      shown.push(...ended(paragraph));
      paragraph = [];
      listing = [];
      continue;
    }

    if (line.startsWith(FENCE) && listing !== null) {
      shown.push(el("pre", "listing", listing.join("\n")));
      listing = null;
      continue;
    }

    if (listing !== null) {
      listing.push(line);
      continue;
    }

    if (line.trim().length === 0) {
      shown.push(...ended(paragraph));
      paragraph = [];
      continue;
    }

    paragraph.push(line);
  }

  shown.push(...ended(paragraph));
  return shown;
}

function ended(paragraph: string[]): HTMLElement[] {
  if (paragraph.length === 0) {
    return [];
  }

  return [el("p", "", ...words(plain(paragraph.join(" "))))];
}

/** `text` with each markdown link as its words. */
function plain(text: string): string {
  return text.replace(LINK, "$1");
}
