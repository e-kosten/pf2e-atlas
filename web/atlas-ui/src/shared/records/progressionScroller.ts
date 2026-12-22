/** Document scrolling reports events on the document and moves the root
 * element's own rectangle. Use viewport coordinates for both kinds of host. */
export function progressionScrollBounds(pane: Element) {
  if (pane === pane.ownerDocument.scrollingElement)
    return { top: 0, bottom: pane.clientHeight };
  const top = pane.getBoundingClientRect().top + pane.clientTop;
  return { top, bottom: top + pane.clientHeight };
}

export function progressionScrollTarget(event: Event) {
  const target = event.target;
  if (target instanceof Document) return target.scrollingElement;
  return target instanceof Element ? target : null;
}

/** The secondary panel shares the host's scroll when the layout stacks. */
export function progressionScrollOwner(panel: HTMLElement) {
  return getComputedStyle(panel).overflowY === "visible"
    ? (progressionScroller(panel) ?? panel)
    : panel;
}

/** The standalone page owns a scroll pane. Explore shares the reader's scroller. */
export function progressionScroller(node: Element | null) {
  for (let parent = node?.parentElement; parent; parent = parent.parentElement) {
    if (/^(auto|scroll)$/.test(getComputedStyle(parent).overflowY)) return parent;
  }
  return document.scrollingElement;
}
