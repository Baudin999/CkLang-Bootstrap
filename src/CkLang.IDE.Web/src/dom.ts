// One way to make an element, so every view builds its DOM alike.

export function el(tag: string, className: string, ...children: (Node | string)[]): HTMLElement {
  const node = document.createElement(tag);
  if (className.length > 0) {
    node.className = className;
  }

  node.append(...children);
  return node;
}

/** `text`, as the compiler and the book write it, with each span between backticks as code. */
export function words(text: string): (Node | string)[] {
  const parts: (Node | string)[] = [];
  const pieces = text.split("`");
  for (let at = 0; at < pieces.length; at++) {
    const piece = pieces[at] ?? "";
    if (at % 2 === 1) {
      parts.push(el("code", "", piece));
      continue;
    }

    parts.push(piece);
  }

  return parts;
}
