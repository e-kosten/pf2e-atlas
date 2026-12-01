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

export function prepareReadingHtml(html: string) {
  const body = DOMPurify.sanitize(html, {
    FORBID_TAGS: ["script", "iframe", "object", "embed", "form"],
    FORBID_ATTR: ["style"],
    ALLOW_DATA_ATTR: true,
    RETURN_DOM: true,
  });
  if (!(body instanceof Element)) return "";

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
