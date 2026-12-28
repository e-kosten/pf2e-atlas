import { useEffectEvent, useLayoutEffect, useRef, type RefObject } from "react";
import type { ListTarget } from "./ProgressionListLayout";
import {
  progressionScrollBounds,
  progressionScrollOwner,
  progressionScrollTarget,
} from "./progressionScroller";

type InspectorFocus = { row?: string; group?: string; control: string };
export type InspectorPosition = {
  inspectorTop?: number;
  outerTop?: number;
  row?: { id: string; offset: number };
  focus?: InspectorFocus;
};

function inspectorOwner(panel: HTMLElement) {
  return panel.closest("[data-progression-inspector-layer], aside");
}

function focusIdentity(element: HTMLElement): InspectorFocus {
  return {
    row: element.closest<HTMLElement>("[data-inspector-row]")?.dataset.inspectorRow,
    group: element.closest<HTMLElement>("[data-group-key]")?.dataset.groupKey,
    control:
      element.dataset.inspectorAction ??
      (element.matches(".progression-graph__choice-navigation")
        ? "navigate"
        : undefined) ??
      (element.matches(".progression-graph__choice-info") ? "details" : undefined) ??
      element.getAttribute("href") ??
      element.getAttribute("aria-label") ??
      element.textContent?.trim() ??
      "",
  };
}

function findInspectorControl(owner: Element, focus: InspectorFocus) {
  return [...owner.querySelectorAll<HTMLElement>("a[href], button, h4")].find(
    (element) => {
      const identity = focusIdentity(element);
      return (
        inspectorOwner(element) === owner &&
        identity.row === focus.row &&
        (focus.row != null || identity.group === focus.group) &&
        identity.control === focus.control
      );
    },
  );
}

function rowHeading(row: HTMLElement) {
  return (
    row.querySelector<HTMLElement>(":scope > .progression-graph__choice-heading") ?? row
  );
}

function readingPosition(
  panel: HTMLElement | null,
  trigger?: HTMLElement,
): InspectorPosition {
  if (!panel) return {};
  const owner = progressionScrollOwner(panel);
  const { top, bottom } = progressionScrollBounds(owner);
  const visible = (row: HTMLElement) => {
    const bounds = rowHeading(row).getBoundingClientRect();
    return bounds.bottom > top + 1 && bounds.top < bottom;
  };
  // A new group can land between the first visible row and the followed
  // row while the reader is away. Preserve the actual point of departure.
  const source = trigger?.closest<HTMLElement>("[data-inspector-row]");
  const anchor =
    source && panel.contains(source) && visible(source)
      ? source
      : [...panel.querySelectorAll<HTMLElement>("[data-inspector-row]")].find(visible);
  return {
    inspectorTop: panel.scrollTop,
    outerTop: owner !== panel ? owner.scrollTop : undefined,
    row: anchor?.dataset.inspectorRow
      ? {
          id: anchor.dataset.inspectorRow,
          offset: rowHeading(anchor).getBoundingClientRect().top - top,
        }
      : undefined,
  };
}

export function useInspectorBookmark(
  bookmark: InspectorPosition | undefined,
  remember: (bookmark: InspectorPosition) => void,
  ready: boolean,
  pendingRows: boolean,
  fullscreen: boolean,
  identity?: string,
  pendingTarget?: RefObject<ListTarget | undefined>,
  onReaderJump?: () => void,
) {
  const scroller = useRef<HTMLDivElement>(null);
  const restoredPanel = useRef<
    { panel: HTMLDivElement; identity?: string } | undefined
  >(undefined);
  const restore = useRef<InspectorPosition | undefined>(undefined);
  const initialFocus = useRef<Element | null>(null);

  useLayoutEffect(() => {
    const panel = scroller.current;
    if (!panel || !ready) return;
    if (
      restoredPanel.current?.panel !== panel ||
      restoredPanel.current.identity !== identity
    ) {
      const previousIdentity = restoredPanel.current?.identity;
      // An explicit section jump takes precedence over an earlier bookmark.
      if (pendingTarget?.current?.explicit) restore.current = undefined;
      else if (previousIdentity !== identity) restore.current = bookmark;
      else restore.current ??= bookmark;
      restoredPanel.current = { panel, identity };
      initialFocus.current = panel.ownerDocument.activeElement;
    }
    if (!restore.current) return;
    function tryRestore() {
      const saved = restore.current;
      if (!panel || !saved || !panel.clientHeight) return;
      const row =
        saved.row &&
        panel.querySelector<HTMLElement>(
          `[data-inspector-row="${CSS.escape(saved.row.id)}"]`,
        );
      if (saved.row && !row && pendingRows) return;
      const pane = progressionScrollOwner(panel);
      const top =
        row && saved.row
          ? pane.scrollTop +
            rowHeading(row).getBoundingClientRect().top -
            progressionScrollBounds(pane).top -
            saved.row.offset
          : pane === panel
            ? saved.inspectorTop
            : saved.outerTop;
      const maxScroll = pane.scrollHeight - pane.clientHeight;
      if (top != null && pendingRows && top > maxScroll + 1) return;
      // In a stacked reader this row takes precedence over the old page
      // offset. An independent inspector or modal has its own scroller.
      if (row && !fullscreen && pane !== panel) onReaderJump?.();
      if (top != null && Math.abs(pane.scrollTop - top) > 0.5) pane.scrollTop = top;
      const focus = saved.focus;
      const owner = inspectorOwner(panel);
      if (focus && owner) {
        const target = findInspectorControl(owner, focus);
        if (!target && pendingRows) return;
        const active = panel.ownerDocument.activeElement;
        if (active === panel.ownerDocument.body || active === initialFocus.current) {
          const control = target ?? owner.querySelector<HTMLElement>("h4");
          control?.focus({ preventScroll: true });
          if (control && control === panel.ownerDocument.activeElement)
            control.scrollIntoView?.({ block: "nearest" });
        }
      }
      restore.current = undefined;
    }
    tryRestore();
    if (!restore.current || typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(tryRestore);
    observer.observe(panel);
    for (const section of panel.children) observer.observe(section);
    return () => observer.disconnect();
    // Restoration is tied to the mounted surface or a requested return, not live saves.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ready, pendingRows, fullscreen, identity]);

  // A stacked inspector scrolls with the reader, standalone pane or modal.
  // Observe that surface only while this layer is active.
  const saveOuter = useEffectEvent((event: Event) => {
    const panel = scroller.current;
    if (!panel || restore.current || event.target === panel) return;
    if (progressionScrollTarget(event) === progressionScrollOwner(panel))
      remember(readingPosition(panel));
  });
  useLayoutEffect(() => {
    const panel = scroller.current;
    if (!panel || !ready) return;
    const onScroll = (event: Event) => {
      if (progressionScrollTarget(event)?.contains(panel)) saveOuter(event);
    };
    panel.ownerDocument.addEventListener("scroll", onScroll, true);
    return () => panel.ownerDocument.removeEventListener("scroll", onScroll, true);
  }, [ready, fullscreen, identity]);

  function rememberFocus(element: HTMLElement) {
    if (!restore.current) remember({ focus: focusIdentity(element) });
  }

  function rememberLink(element: HTMLElement) {
    const focus = focusIdentity(element);
    remember({ ...readingPosition(scroller.current, element), focus });
    return JSON.stringify(focus);
  }

  return {
    scroller,
    rememberFocus,
    rememberLink,
    snapshot: (element?: HTMLElement) => ({
      ...readingPosition(scroller.current, element),
      focus: element ? focusIdentity(element) : undefined,
    }),
    restoreOnReveal: (position: InspectorPosition) => {
      restore.current = position;
      initialFocus.current = scroller.current?.ownerDocument.activeElement ?? null;
    },
    restoreAfterModalOpen: (focus: InspectorFocus | undefined) => {
      const panel = scroller.current;
      if (!panel || !focus) return;
      const owner = inspectorOwner(panel);
      const active = panel.ownerDocument.activeElement;
      // The modal can move focus to its Close button after the inspector restores it.
      if (
        !owner ||
        !active?.matches(".ant-modal-close") ||
        active.closest(".ant-modal") !== owner.closest(".ant-modal")
      )
        return;
      initialFocus.current = active;
      const target = findInspectorControl(owner, focus);
      (target ?? (!pendingRows ? owner.querySelector<HTMLElement>("h4") : null))?.focus(
        {
          preventScroll: true,
        },
      );
    },
    onScroll: () => {
      if (!restore.current && scroller.current)
        remember(readingPosition(scroller.current));
    },
    acceptInput: () => {
      restore.current = undefined;
    },
  };
}
