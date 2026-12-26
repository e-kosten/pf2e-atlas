import type { ProgressionTarget } from "../../app/progressionLocation";
import type { GraphItem } from "./progressionGraphModel";
import type { GraphVisitSnapshot } from "./progressionGraphSession";

export function graphSubject(item: GraphItem): ProgressionTarget | undefined {
  if (item.target) return item.target;
  if (item.subjectKey) return { kind: "requirement", key: item.subjectKey };
  if (item.kind === "record" && item.navigation)
    return { kind: "record", record_key: item.navigation.record_key };
}

export function graphInspectionTarget(saved?: GraphVisitSnapshot) {
  if (!saved?.frame || saved.staleError) return;
  const id = saved.selected ?? saved.frame.graph.anchor;
  const item =
    saved.frame.canvas.items.get(id) ??
    (saved.active?.anchor === id ? saved.active.preview : undefined);
  if (!item) return;
  return saved.active?.anchor === id ? saved.active.target : graphSubject(item);
}

function matches(first: ProgressionTarget, second?: ProgressionTarget) {
  return (
    first.visit_scope === second?.visit_scope &&
    (first.kind === "record"
      ? second?.kind === "record" && first.record_key === second.record_key
      : first.kind === second?.kind && first.key === second.key)
  );
}

export function activeArrival(saved: GraphVisitSnapshot, item: GraphItem) {
  const active = saved.active;
  if (active?.offer) return item.arrivals?.find((a) => a.step.offer === active.offer);
  if (active) {
    const exact = item.arrivals?.filter((a) => matches(a.target, active.target));
    if (exact?.length === 1) return exact[0];
  }
  if (item.arrivals?.length === 1) return item.arrivals[0];
}

export function unresolvedVisits(saved?: GraphVisitSnapshot) {
  if (!saved?.frame || saved.staleError) return;
  const id = saved.selected ?? saved.frame.graph.anchor;
  const item = saved.frame.canvas.items.get(id);
  if (!item?.arrivals || item.arrivals.length < 2 || activeArrival(saved, item)) return;
  if (item.arrivals.every((a) => matches(a.target, item.arrivals?.[0]?.target))) return;
  return item.arrivals;
}

export function followVisit(
  saved: GraphVisitSnapshot,
  id: string,
  path?: import("./progressionGraphModel").GraphPath,
): GraphVisitSnapshot["active"] {
  const frame = saved.frame;
  if (!frame) return;
  const card = frame.canvas.items.get(id);
  const from = frame.canvas.items.get(saved.selected ?? frame.graph.anchor);
  if (card?.arrivals?.length) {
    const prior = from && activeArrival(saved, from);
    const provider = from && graphSubject(from);
    const offer =
      prior?.step.offer ??
      saved.active?.offer ??
      (!from?.arrivals?.length ? from?.step?.offer : undefined);
    const matching = card.arrivals.filter(
      (a) => a.step.offer === offer || (offer && a.predecessor === offer),
    );
    const direct = card.arrivals.filter(
      (a) => provider?.kind === "record" && a.step.provider === provider.record_key,
    );
    const selected =
      card.arrivals.length === 1
        ? card.arrivals[0]
        : matching.length === 1
          ? matching[0]
          : direct.length === 1
            ? direct[0]
            : path?.evidence && !unresolvedVisits(saved)
              ? card.arrivals.find((a) => a.step.offer === path.evidence?.step.offer)
              : undefined;
    if (selected)
      return {
        anchor: id,
        offer: selected.step.offer,
        target:
          (selected.target.kind === "pool" &&
            saved.poolVisits?.get(selected.step.offer)) ||
          selected.target,
      };
    return;
  }
  if (path?.anchor === id) return { anchor: id, target: path.owner, path: path.id };
  const target = saved.poolVisits?.get(id);
  if (target) return { anchor: id, target };
}
