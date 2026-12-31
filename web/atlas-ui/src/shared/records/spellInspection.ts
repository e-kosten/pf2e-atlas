import { createContext, useContext, useLayoutEffect, useRef, useState } from "react";
import { useQuery, useQueryClient, type QueryKey } from "@tanstack/react-query";
import type {
  ClassCastingView,
  ProgressionLinkView as Link,
} from "../../generated/atlas";
import { progressionVisitQueryOptions } from "./progressionVisit";
import { classBranch } from "./spellOffer";
import { progressionScroller, progressionScrollBounds } from "./progressionScroller";

export const SpellVisit = createContext<QueryKey | undefined>(undefined);

export type Inspection = {
  level: number | null;
  offer?: string;
  branch?: string;
};

export function milestone(link: Link, schedule?: ClassCastingView | null) {
  const step = link.step;
  const spell = step?.spell;
  if (!spell) return null;
  const level = spell.scheduled_level;
  if (level != null) return level;
  // Admitted class tables start with the checked acquisition of their feature.
  if (
    schedule &&
    step.provider === schedule.feature.record_key &&
    spell.schedule_track &&
    spell.source.effect.kind === "rule" &&
    spell.source.effect.rule.trigger.kind === "acquisition"
  ) {
    return (
      schedule.tracks.find((t) => t.track === spell.schedule_track)?.levels[0]?.level ??
      null
    );
  }
  return null;
}

export function distinctClassLabels(links: readonly Link[]) {
  // Class alternatives can have identical counts, traditions and ranks.
  // Use the class names only if they distinguish every visible offer.
  const classes = links.map((link) => classBranch(link.step?.spell));
  return classes.every((name): name is string => !!name) &&
    new Set(classes).size === links.length
    ? classes
    : undefined;
}

export function atLevel(
  links: readonly Link[],
  level: number | null,
  schedule?: ClassCastingView | null,
) {
  return links.filter((link) => milestone(link, schedule) === level);
}

export function useSpellInspection<T = Inspection>(identity: string) {
  const visit = useContext(SpellVisit);
  const client = useQueryClient();
  const key = visit ? [...visit, identity] : ["no-spell-visit", identity];
  const { data } = useQuery({
    ...(visit ? progressionVisitQueryOptions : {}),
    queryKey: key,
    queryFn: (): T | null => null,
    enabled: false,
  });
  const [local, setLocal] = useState<{ identity: string; value: T }>();
  const id = JSON.stringify(key);
  const value = visit
    ? (data ?? undefined)
    : local?.identity === id
      ? local.value
      : undefined;
  return [
    value,
    (next: T) => {
      if (visit) client.setQueryData(key, next);
      else setLocal({ identity: id, value: next });
    },
  ] as const;
}

// Measure the reading column after the outline and embedded host have taken
// their space. A mode change transfers keyboard focus only within the picker.
export function useScheduleLayout(compact: boolean) {
  const root = useRef<HTMLDivElement>(null);
  const [wide, setWide] = useState(false);
  const transfer = useRef(false);
  useLayoutEffect(() => {
    const node = root.current;
    if (!node || compact) return;
    const measure = () => {
      const fits =
        node.clientWidth >=
        (window.matchMedia?.("(pointer: coarse)").matches ? 46 : 44) *
          Math.max(
            parseFloat(getComputedStyle(document.documentElement).fontSize),
            parseFloat(getComputedStyle(node).fontSize),
          );
      if (fits === wide) return;
      transfer.current =
        !!node.contains(document.activeElement) &&
        !!document.activeElement?.closest(".spell-levels");
      setWide(fits);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    return () => observer.disconnect();
  }, [compact, wide]);
  useLayoutEffect(() => {
    if (!transfer.current) return;
    transfer.current = false;
    const control = root.current?.querySelector<HTMLElement>(
      ".spell-levels button[aria-pressed=true], .spell-levels input",
    );
    if (!control) return;
    control.focus({ preventScroll: true });
    // Reflow can move the picker to the opposite end of the schedule.
    // Wait for reader anchoring and only reveal a displaced focus target.
    const frame = requestAnimationFrame(() => {
      if (document.activeElement !== control) return;
      const target = control.closest<HTMLElement>(".spell-picker") ?? control;
      const pane = progressionScroller(root.current);
      if (!pane) return;
      const bounds = progressionScrollBounds(pane);
      const rect = target.getBoundingClientRect();
      if (rect.top < bounds.top || rect.bottom > bounds.bottom)
        target.scrollIntoView({ block: "center" });
    });
    return () => cancelAnimationFrame(frame);
  }, [wide]);

  // The selected benefit stays at the foot of a tall pane. For short
  // panes and wrapped benefits leave it in flow. A focused row (including
  // Tab navigation) always takes precedence over docking the summary.
  useLayoutEffect(() => {
    const node = root.current;
    const pane = progressionScroller(node);
    const panel = node?.querySelector<HTMLElement>(".spell-stack .spell-focus");
    if (!wide || !node || !pane || !panel || typeof ResizeObserver === "undefined")
      return;
    const measure = () => {
      const height = panel.offsetHeight;
      const bottom =
        pane === document.scrollingElement
          ? pane.clientHeight
          : pane.getBoundingClientRect().bottom;
      const focused = node.querySelector<HTMLElement>(".spell-matrix :focus");
      const room =
        pane.clientHeight > height * 3 &&
        pane.clientHeight >= 28 * parseFloat(getComputedStyle(node).fontSize);
      // Sticky offsets use the scrollport padding box. Align the lower
      // edge with the visible clip, including embedded reader insets.
      const inset =
        pane === document.scrollingElement
          ? "0px"
          : "-" + getComputedStyle(pane).paddingBlockEnd;
      node.style.setProperty("--benefit-inset", inset);
      const covered =
        focused && focused.getBoundingClientRect().bottom > bottom - height - 8;
      node.toggleAttribute("data-dock", room && !covered);
      node.style.setProperty("--benefit-clearance", room ? height + 12 + "px" : "0px");
    };
    const observer = new ResizeObserver(measure);
    observer.observe(panel);
    observer.observe(pane);
    node.addEventListener("focusin", measure);
    measure();
    return () => {
      node.removeEventListener("focusin", measure);
      observer.disconnect();
      node.removeAttribute("data-dock");
    };
  }, [wide]);

  // Retain just the space the scroller would otherwise lose at its end.
  // Release it as soon as the reader scrolls back up or leaves this section.
  const retain = () => {
    const node = root.current;
    const pane = progressionScroller(node);
    if (!node || !pane) return;
    const spare = pane.scrollHeight - pane.clientHeight - pane.scrollTop;
    node.style.minBlockSize = Math.max(0, node.offsetHeight - spare) + "px";
  };
  useLayoutEffect(() => {
    const node = root.current;
    const pane = progressionScroller(node);
    if (!node || !pane) return;
    const trim = () => {
      if (!node.style.minBlockSize) return;
      const min = parseFloat(node.style.minBlockSize);
      const spare = pane.scrollHeight - pane.clientHeight - pane.scrollTop;
      if (spare > 0) node.style.minBlockSize = min > spare ? min - spare + "px" : "";
    };
    const target = pane === document.scrollingElement ? document : pane;
    target.addEventListener("scroll", trim);
    return () => target.removeEventListener("scroll", trim);
  }, [wide]);
  return { root, wide, retain };
}
