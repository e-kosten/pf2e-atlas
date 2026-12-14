import DOMPurify from "dompurify";

const blankWrappers = new Set([
  "b",
  "br",
  "div",
  "em",
  "i",
  "p",
  "s",
  "small",
  "span",
  "strong",
  "sub",
  "sup",
  "u",
]);

function hasReadingAttributes(element: Element) {
  // A source section can mark each list item, including blank ones.
  return element
    .getAttributeNames()
    .some((name) => name !== "data-atlas-source-section");
}

function isBlankMarkup(node: Node): boolean {
  if (node.nodeType === Node.TEXT_NODE) return !node.textContent?.trim();
  if (node.nodeType === Node.COMMENT_NODE) return true;
  return (
    node instanceof Element &&
    blankWrappers.has(node.localName) &&
    !hasReadingAttributes(node) &&
    Array.from(node.childNodes).every(isBlankMarkup)
  );
}

function withoutWhitespace(nodes: NodeListOf<ChildNode>) {
  return Array.from(nodes).filter(
    (node) => node.nodeType !== Node.TEXT_NODE || node.textContent?.trim(),
  );
}

function omitTerminalParagraph(body: Element, ordinal: number) {
  const nodes = withoutWhitespace(body.childNodes);
  const last = nodes[nodes.length - 1];
  if (!(last instanceof HTMLParagraphElement) || last.hasAttributes()) return;
  const children = withoutWhitespace(last.childNodes);
  if (children.length !== 1) return;
  const child = children[0];
  const contents =
    child instanceof HTMLElement && child.localName === "em" && !child.hasAttributes()
      ? withoutWhitespace(child.childNodes)
      : children;
  const marker = contents[0];
  if (
    contents.length === 1 &&
    marker instanceof Element &&
    marker.getAttribute("data-atlas-reference") === String(ordinal) &&
    marker
      .getAttributeNames()
      .every(
        (name) =>
          name === "data-atlas-reference" || name === "data-atlas-reference-binding",
      ) &&
    Array.from(marker.childNodes).every((node) => node.nodeType === Node.TEXT_NODE)
  ) {
    last.remove();
  }
}

export function prepareReadingHtml(html: string, omitTerminalReference?: number) {
  const body = DOMPurify.sanitize(html, {
    FORBID_TAGS: ["script", "iframe", "object", "embed", "form"],
    FORBID_ATTR: ["style"],
    ALLOW_DATA_ATTR: true,
    RETURN_DOM: true,
  });
  if (!(body instanceof Element)) return "";
  if (omitTerminalReference !== undefined)
    omitTerminalParagraph(body, omitTerminalReference);

  // Visit nested lists first so their removal can also empty a parent item.
  for (const list of Array.from(body.querySelectorAll("ul")).reverse()) {
    for (const item of Array.from(list.children)) {
      if (
        item.localName === "li" &&
        !hasReadingAttributes(item) &&
        Array.from(item.childNodes).every(isBlankMarkup)
      ) {
        // Rule-tag help is addressed by position in its prepared list.
        if (list.hasAttribute("data-atlas-rule-tags")) item.setAttribute("hidden", "");
        else item.remove();
      }
    }
    if (Array.from(list.childNodes).every(isBlankMarkup)) list.remove();
  }
  return body.innerHTML;
}
