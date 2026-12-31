import { canFocusTabElement } from "../../app/DesktopTabContext";
import type { QueryClient, InfiniteData, QueryKey } from "@tanstack/react-query";
import type { ProgressionOpener } from "./progressionVisit";
import { progressionScroller } from "./progressionScroller";
import { progressionInputElement } from "./progressionPathVisit";

function matchingOpenerLinks(pane: HTMLElement | null, href: string) {
  return [...(pane?.querySelectorAll<HTMLAnchorElement>("a[href]") ?? [])].filter(
    (link) => link.href === href && canFocusTabElement(link),
  );
}

export function captureWorkspaceOpener(
  client: QueryClient,
  entry: string,
  trigger: HTMLElement,
  pane: HTMLElement | null,
  toolbar?: HTMLElement | null,
): ProgressionOpener | undefined {
  const sectionKey = trigger.closest<HTMLElement>("[data-progression-pages]")?.dataset
    .progressionPages;
  const key = sectionKey ? (JSON.parse(sectionKey) as QueryKey) : undefined;
  const section = key ? client.getQueryData<InfiniteData<unknown>>(key) : undefined;
  const scroller = progressionScroller(pane?.firstElementChild ?? pane);
  // The popover link is destroyed on navigation. Restore its persistent button.
  const pathTrigger =
    trigger.dataset.progressionPathTrigger ??
    trigger.closest<HTMLElement>("[data-progression-path-choice]")?.dataset
      .progressionPathChoice;
  if (pathTrigger) return { pathTrigger, entry, scroll: scroller?.scrollTop };
  const input = trigger.closest<HTMLElement>("[data-progression-input]")?.dataset
    .progressionInput;
  if (input) return { modifier: true, input, entry, scroll: scroller?.scrollTop };
  return trigger instanceof HTMLAnchorElement ||
    trigger.closest(".progression-modifier")
    ? {
        entry,
        ...(trigger instanceof HTMLAnchorElement
          ? {
              href: trigger.href,
              header: !pane?.contains(trigger),
              occurrence: matchingOpenerLinks(
                pane?.contains(trigger)
                  ? pane
                  : (toolbar ?? pane?.parentElement ?? null),
                trigger.href,
              ).indexOf(trigger),
            }
          : { modifier: true as const }),
        scroll: scroller?.scrollTop,
        offset:
          scroller && trigger instanceof HTMLAnchorElement && pane?.contains(trigger)
            ? trigger.getBoundingClientRect().top - scroller.getBoundingClientRect().top
            : undefined,
        section:
          key && section && section.pages.length > 1
            ? { key, data: section }
            : undefined,
      }
    : undefined;
}

export function restoreWorkspaceOpener(
  client: QueryClient,
  origin: ProgressionOpener,
  pane: HTMLElement,
  fallback: HTMLElement | null,
  hostToolbar?: HTMLElement | null,
) {
  const section = origin.section;
  if (section) {
    const current = client.getQueryData<InfiniteData<unknown>>(section.key);
    if (!current || current.pages.length < section.data.pages.length)
      client.setQueryData(section.key, section.data);
  }
  const findOpener = () => {
    if ("pathTrigger" in origin)
      return [
        ...pane.querySelectorAll<HTMLElement>("[data-progression-path-trigger]"),
      ].find((button) => button.dataset.progressionPathTrigger === origin.pathTrigger);
    if (origin.input) return progressionInputElement(pane, origin.input);
    const toolbar = hostToolbar ?? pane.parentElement;
    if (origin.modifier)
      return toolbar?.querySelector<HTMLInputElement>(".progression-modifier input");
    return matchingOpenerLinks(origin.header ? toolbar : pane, origin.href)[
      origin.occurrence
    ];
  };
  const restore = () => {
    const link = findOpener();
    if (!link) return false;
    const scroller = progressionScroller(pane.firstElementChild ?? pane);
    if (scroller && origin.offset != null) {
      const position =
        link.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
      scroller.scrollTop += position - origin.offset;
    } else if (scroller && origin.scroll != null) scroller.scrollTop = origin.scroll;
    link.focus({ preventScroll: true });
    link.scrollIntoView?.({ block: "nearest" });
    return true;
  };
  if (restore()) return;
  fallback?.focus({ preventScroll: true });
  const observer = new MutationObserver(() => {
    const focused = pane.ownerDocument.activeElement;
    if (focused !== fallback && focused !== pane.ownerDocument.body)
      observer.disconnect();
    else if (restore()) observer.disconnect();
  });
  observer.observe(pane, { childList: true, subtree: true });
  return () => observer.disconnect();
}
