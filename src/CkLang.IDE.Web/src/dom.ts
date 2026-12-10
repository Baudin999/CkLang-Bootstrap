// One way to make an element, so every view builds its DOM alike.

export function el(tag: string, className: string, ...children: (Node | string)[]): HTMLElement {
  const node = document.createElement(tag);
  if (className.length > 0) {
    node.className = className;
  }

  node.append(...children);
  return node;
}
