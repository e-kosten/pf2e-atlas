import { useLayoutEffect, useRef } from "react";
import type { GraphBookmark } from "./progressionGraphSession";

function focusIdentity(element: HTMLElement): NonNullable<GraphBookmark["focus"]> {
  return {
    row: element.closest<HTMLElement>("[data-inspector-row]")?.dataset.inspectorRow,
    control:
      element.getAttribute("href") ??
      element.getAttribute("aria-label") ??
      element.textContent?.trim() ??
      "",
  };
}

export function useInspectorBookmark(
  bookmark: GraphBookmark | undefined,
  remember: (bookmark: GraphBookmark) => void,
  ready: boolean,
  pendingRows: boolean,
  fullscreen: boolean,
) {
  const scroller = useRef<HTMLDivElement>(null);
  const restore = useRef(bookmark);
  const initialFocus = useRef<Element | null>(null);

  useLayoutEffect(() => {
    const panel = scroller.current;
    if (!panel || !ready || !restore.current) return;
    initialFocus.current ??= panel.ownerDocument.activeElement;
    function tryRestore() {
      const saved = restore.current;
      if (!panel || !saved || !panel.clientHeight) return;
      const maxScroll = panel.scrollHeight - panel.clientHeight;
      if (pendingRows && (saved.inspectorTop ?? 0) > maxScroll + 1) return;
      if (saved.inspectorTop != null) panel.scrollTop = saved.inspectorTop;
      const focus = saved.focus;
      const owner = panel.closest("aside");
      if (focus && owner) {
        const target = [
          ...owner.querySelectorAll<HTMLElement>("a[href], button, h4"),
        ].find((element) => {
          const identity = focusIdentity(element);
          return identity.row === focus.row && identity.control === focus.control;
        });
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
  }, [ready, pendingRows, fullscreen]);

  function rememberFocus(element: HTMLElement) {
    if (!restore.current) remember({ focus: focusIdentity(element) });
  }

  function rememberLink(element: HTMLElement) {
    const focus = focusIdentity(element);
    remember({ focus, inspectorTop: scroller.current?.scrollTop });
    return JSON.stringify(focus);
  }

  return {
    scroller,
    rememberFocus,
    rememberLink,
    onScroll: () => {
      if (!restore.current && scroller.current)
        remember({ inspectorTop: scroller.current.scrollTop });
    },
    acceptInput: () => {
      restore.current = undefined;
    },
  };
}
