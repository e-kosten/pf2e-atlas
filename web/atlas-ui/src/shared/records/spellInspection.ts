import { createContext, useContext, useLayoutEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import type {
  ClassCastingView,
  ProgressionLinkView as Link,
} from "../../generated/atlas";
import { progressionScroller } from "./progressionScroller";

export const SpellVisit = createContext<string | undefined>(undefined);

export type Inspection = {
  level: number | null;
  offer?: string;
  expanded?: boolean;
  path?: string;
};

export function milestone(link: Link, schedule?: ClassCastingView | null) {
  const step = link.step;
  const spell = step?.spell;
  if (!spell) return null;
  const level = spell.source.level ?? spell.trigger?.level;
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

export function atLevel(
  links: readonly Link[],
  level: number | null,
  schedule?: ClassCastingView | null,
) {
  return links.filter((link) => milestone(link, schedule) === level);
}

export function useSpellInspection(identity: string) {
  const visit = useContext(SpellVisit);
  const client = useQueryClient();
  const key = ["spell-inspection", visit, identity];
  const [local, setLocal] = useState<{ identity: string; value: Inspection }>();
  const id = JSON.stringify(key);
  const value =
    local?.identity === id
      ? local.value
      : visit
        ? client.getQueryData<Inspection>(key)
        : undefined;
  return [
    value,
    (next: Inspection) => {
      setLocal({ identity: id, value: next });
      if (visit) client.setQueryData(key, next);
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
        49 * parseFloat(getComputedStyle(document.documentElement).fontSize);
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
    root.current
      ?.querySelector<HTMLElement>(
        ".spell-levels button[aria-pressed=true], .spell-levels input",
      )
      ?.focus({ preventScroll: true });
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
