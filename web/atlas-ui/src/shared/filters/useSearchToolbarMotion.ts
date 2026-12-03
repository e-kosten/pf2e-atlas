import { useLayoutEffect, useRef, type RefObject } from "react";

const motion = { duration: 160, easing: "ease-out" };
const reducedMotion = "(prefers-reduced-motion: reduce)";

export function useSearchToolbarMotion(
  enabled: boolean,
  compactDisclosureOpen: boolean | undefined,
  fieldIds: readonly string[],
  toolbar: RefObject<HTMLElement | null>,
  chrome: RefObject<HTMLDivElement | null>,
  quickControls: RefObject<HTMLDivElement | null>,
  disclosure: RefObject<HTMLButtonElement | null>,
) {
  const previousFields = useRef<readonly string[]>([]);

  // Compact disclosures settle immediately so controls can be tapped as soon as they open.
  useLayoutEffect(() => {
    const frame = toolbar.current;
    const content = chrome.current;
    if (!enabled || !frame?.animate || !content) return;

    const preference = window.matchMedia(reducedMotion);
    const toggle = compactDisclosureOpen === undefined ? disclosure.current : null;
    let settled = frame.getBoundingClientRect();
    let settledToggleWidth = toggle?.getBoundingClientRect().width;
    let resize: Animation | undefined;
    let toggleResize: Animation | undefined;
    const stop = () => {
      resize?.cancel();
      toggleResize?.cancel();
    };
    const observer = new ResizeObserver(() => {
      const start =
        resize?.playState === "running" ? frame.getBoundingClientRect() : settled;
      const startToggleWidth =
        toggleResize?.playState === "running"
          ? toggle?.getBoundingClientRect().width
          : settledToggleWidth;
      stop();
      const end = frame.getBoundingClientRect();
      const endToggleWidth = toggle?.getBoundingClientRect().width;
      settled = end;
      settledToggleWidth = endToggleWidth;
      if (
        preference.matches ||
        !start.height ||
        !end.height ||
        start.width !== end.width
      )
        return;
      if (
        toggle &&
        startToggleWidth &&
        endToggleWidth &&
        startToggleWidth !== endToggleWidth
      ) {
        toggleResize = toggle.animate(
          [startToggleWidth, endToggleWidth].map((width) => ({
            inlineSize: `${width}px`,
            overflow: "clip",
          })),
          motion,
        );
      }
      if (Math.abs(start.height - end.height) < 1) return;
      // Clip the newly wrapped controls while the results pane makes room for them.
      resize = frame.animate(
        [start.height, end.height].map((height) => ({
          height: `${height}px`,
          clipPath: "inset(0)",
        })),
        motion,
      );
    });
    observer.observe(content);
    preference.addEventListener("change", stop);
    return () => {
      observer.disconnect();
      preference.removeEventListener("change", stop);
      stop();
    };
  }, [chrome, compactDisclosureOpen, disclosure, enabled, toolbar]);

  useLayoutEffect(() => {
    const previous = previousFields.current;
    previousFields.current = enabled ? fieldIds : [];
    if (!enabled || !previous.length || !fieldIds.some((id) => !previous.includes(id)))
      return;
    if (window.matchMedia(reducedMotion).matches) return;
    for (const control of quickControls.current?.querySelectorAll<HTMLElement>(
      "[data-quick-field]",
    ) ?? []) {
      const id = control.dataset.quickField;
      if (id && !previous.includes(id))
        control.animate?.([{ opacity: 0.55 }, { opacity: 1 }], motion);
    }
  }, [enabled, fieldIds, quickControls]);
}
