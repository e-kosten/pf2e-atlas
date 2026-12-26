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

// A late group or its actions can push the current row out of reach.
// Remember a live node only while the reader stays in the same scroll pane.
// Re-measure the residual shift so native scroll anchoring is never doubled.
export function trackProgressionReading(
  body: HTMLElement,
  surface: "list" | "inspector",
) {
  const doc = body.ownerDocument;
  const inspector = surface === "inspector";
  const owner = inspector ? progressionScrollOwner : progressionScroller;
  const pending = () =>
    inspector
      ? body.hasAttribute("data-inspecting")
      : !!body.querySelector(".progression-list-status");
  // Incoming/Outgoing links can appear above the inspector while its rows
  // load. The inspector itself moves, so anchor to the viewport there.
  const position = (node: Element, pane: Element) =>
    node.getBoundingClientRect().top -
    (inspector ? 0 : progressionScrollBounds(pane).top);
  let anchor:
    { node: Element; pane: Element; offset: number; adjustedTop?: number } | undefined;
  const capture = (event: Event) => {
    if (event.type === "scroll") {
      const source = progressionScrollTarget(event);
      if (!source?.contains(body)) return;
      // Our own correction must not replace a tapped row with a newly
      // inserted one when another response follows in the next frame.
      if (source === anchor?.pane && source.scrollTop === anchor.adjustedTop) return;
    }
    // WebKit can focus the enclosing section on tap. Keep the more
    // specific button under the finger through Draw → Follow.
    if (
      inspector &&
      event.type === "focusin" &&
      anchor &&
      event.target instanceof Element &&
      event.target.contains(anchor.node)
    )
      return;
    anchor = undefined;
    if (event.type === "pointerdown" && !inspector) return;
    if (inspector && !pending()) return;
    const pane = owner(body);
    if (!pane?.clientHeight) return;
    const { top, bottom } = progressionScrollBounds(pane);
    const visible = (node: Element) => {
      const rect = node.getBoundingClientRect();
      return rect.bottom > top && rect.top < bottom;
    };
    // A touch button does not necessarily take focus on WebKit.
    const pointer = event.type === "pointerdown";
    const target =
      pointer && event.target instanceof Element
        ? event.target.closest("button,a,[data-progression-input]")
        : doc.activeElement;
    // A jump can focus a still-empty direction. Its first visible row may
    // belong to the opposite direction until the requested page arrives.
    // Keep the section in place while its start is visible, then follow
    // the reading position normally once the user scrolls past it.
    const section =
      inspector &&
      target?.matches("[data-inspector-direction]") &&
      target.getBoundingClientRect().top >= top - 1;
    const node =
      target &&
      body.contains(target) &&
      visible(target) &&
      (!inspector ||
        section ||
        target.closest("[data-inspector-row], [data-progression-input]"))
        ? target
        : !pointer && pane.scrollTop > 0 && pending()
          ? [
              ...body.querySelectorAll(
                inspector
                  ? "[data-inspector-row] > .progression-graph__choice-heading"
                  : "[data-progression-subject]",
              ),
            ].find(visible)
          : undefined;
    if (node) anchor = { node, pane, offset: position(node, pane) };
  };
  const observer = new MutationObserver(() => {
    if (!anchor) return;
    const { node, pane, offset } = anchor;
    if (!body.contains(node) || !node.getClientRects().length || owner(body) !== pane) {
      anchor = undefined;
      return;
    }
    const delta = position(node, pane) - offset;
    if (Math.abs(delta) > 1) {
      pane.scrollTop += delta;
      anchor.adjustedTop = pane.scrollTop;
    }
    if (inspector && !pending()) anchor = undefined;
  });
  observer.observe(body, { childList: true, subtree: true, characterData: true });
  doc.addEventListener("scroll", capture, true);
  doc.addEventListener("pointerdown", capture, true);
  body.addEventListener("focusin", capture);
  // A programmatic section jump runs before the browser fires its scroll
  // event. Rebase immediately so an intervening mutation cannot restore the
  // previously visible row. Card navigation can leave focus on the canvas.
  function anchorAt(node: Element) {
    const pane = owner(body);
    anchor =
      pane && pending() && body.contains(node)
        ? { node, pane, offset: position(node, pane), adjustedTop: pane.scrollTop }
        : undefined;
  }
  function disconnect() {
    observer.disconnect();
    doc.removeEventListener("scroll", capture, true);
    doc.removeEventListener("pointerdown", capture, true);
    body.removeEventListener("focusin", capture);
  }
  return { anchorAt, disconnect };
}
