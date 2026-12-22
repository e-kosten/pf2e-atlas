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
