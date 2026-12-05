import { useLayoutEffect, useRef } from "react";

type InspectorFocus = { row?: string; control: string };
export type InspectorPosition = {
  inspectorTop?: number;
  row?: { id: string; offset: number };
  focus?: InspectorFocus;
};

function inspectorOwner(panel: HTMLElement) {
  return panel.closest("[data-progression-inspector-layer], aside");
}

function focusIdentity(element: HTMLElement): InspectorFocus {
  return {
    row: element.closest<HTMLElement>("[data-inspector-row]")?.dataset.inspectorRow,
    control:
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

function readingPosition(panel: HTMLElement | null): InspectorPosition {
  if (!panel) return {};
  const top = panel.getBoundingClientRect().top;
  const first = [...panel.querySelectorAll<HTMLElement>("[data-inspector-row]")].find(
    (row) => rowHeading(row).getBoundingClientRect().bottom > top + 1,
  );
  return {
    inspectorTop: panel.scrollTop,
    row: first?.dataset.inspectorRow
      ? {
          id: first.dataset.inspectorRow,
          offset: rowHeading(first).getBoundingClientRect().top - top,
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
      if (previousIdentity !== identity) restore.current = bookmark;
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
      const top =
        row && saved.row
          ? panel.scrollTop +
            rowHeading(row).getBoundingClientRect().top -
            panel.getBoundingClientRect().top -
            saved.row.offset
          : saved.inspectorTop;
      const maxScroll = panel.scrollHeight - panel.clientHeight;
      if (top != null && pendingRows && top > maxScroll + 1) return;
      if (top != null && Math.abs(panel.scrollTop - top) > 0.5) panel.scrollTop = top;
      const focus = saved.focus;
      const owner = inspectorOwner(panel);
      if (focus && owner) {
        const target = findInspectorControl(owner, focus);
        if (!target && pendingRows) return;
        const active = panel.ownerDocument.activeElement;
        if (active === panel.ownerDocument.body || active === initialFocus.current)
          (target ?? owner.querySelector<HTMLElement>("h4"))?.focus({
            preventScroll: true,
          });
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

  function rememberFocus(element: HTMLElement) {
    if (!restore.current) remember({ focus: focusIdentity(element) });
  }

  function rememberLink(element: HTMLElement) {
    const focus = focusIdentity(element);
    remember({ ...readingPosition(scroller.current), focus });
    return JSON.stringify(focus);
  }

  return {
    scroller,
    rememberFocus,
    rememberLink,
    snapshot: (element?: HTMLElement) => ({
      ...readingPosition(scroller.current),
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
