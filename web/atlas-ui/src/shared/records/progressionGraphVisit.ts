import type { ProgressionTarget } from "../../app/progressionLocation";
import type { Arrival, GraphItem, GraphPath } from "./progressionGraphModel";
import { sameTarget } from "./progressionContextQueries";
import type { GraphVisitSnapshot } from "./progressionGraphSession";

export function graphSubject(item: GraphItem): ProgressionTarget | undefined {
  if (item.target) return item.target;
  if (item.subjectKey) return { kind: "requirement", key: item.subjectKey };
  if (item.kind === "record" && item.navigation)
    return { kind: "record", record_key: item.navigation.record_key };
}

// Drawing and measuring an equivalent set can use one verified read. Links,
// transfers and edits must resolve an actual visit or ask for one instead.
export function graphReadTarget(saved?: GraphVisitSnapshot) {
  if (!saved?.frame || saved.staleError) return;
  const id = saved.selected ?? saved.frame.graph.anchor;
  const item =
    saved.frame.canvas.items.get(id) ??
    (saved.active?.anchor === id ? saved.active.preview : undefined);
  if (!item) return;
  if (saved.active?.anchor === id) return saved.active.target;
  const arrival = activeArrival(saved, item);
  return arrival ? arrivalTarget(saved, arrival) : graphSubject(item);
}

export function graphInspectionTarget(saved?: GraphVisitSnapshot) {
  return unresolvedVisits(saved) ? undefined : graphReadTarget(saved);
}

export function arrivalTarget(saved: GraphVisitSnapshot, arrival: Arrival) {
  const remembered = saved.poolVisits?.get(arrival.step.offer);
  return remembered &&
    remembered.kind !== "record" &&
    arrival.target.kind === remembered.kind &&
    arrival.target.key === remembered.key
    ? remembered
    : arrival.target;
}

export function activeArrival(saved: GraphVisitSnapshot, item: GraphItem) {
  const active = saved.active;
  if (active?.offer) return item.arrivals?.find((a) => a.step.offer === active.offer);
  if (active) {
    const exact = item.arrivals?.filter((a) =>
      sameTarget(arrivalTarget(saved, a), active.target),
    );
    // Drawing a single supplier beside an explicit general visit does not
    // switch that visit to the supplier's rules.
    return exact?.length === 1 ? exact[0] : undefined;
  }
  if (item.arrivals?.length === 1) return item.arrivals[0];
}

export function unresolvedVisits(saved?: GraphVisitSnapshot) {
  if (!saved?.frame || saved.staleError) return;
  const id = saved.selected ?? saved.frame.graph.anchor;
  const item = saved.frame.canvas.items.get(id);
  if (!item?.arrivals || item.arrivals.length < 2 || activeArrival(saved, item)) return;
  const distinct = item.arrivals.filter((arrival, index, all) => {
    const target = arrivalTarget(saved, arrival);
    return all.findIndex((a) => sameTarget(arrivalTarget(saved, a), target)) === index;
  });
  if (distinct.length > 1) return distinct;
}

// An explicit jump may cross between two occurrences of the same card.
// Do not let the previous arrival win over the chosen connector.
export function explicitVisit(
  saved: GraphVisitSnapshot,
  id: string,
  path: GraphPath,
): GraphVisitSnapshot["active"] {
  const card = saved.frame?.canvas.items.get(id);
  const evidence = path.evidence;
  if (path.anchor === id) {
    const offer =
      path.inputOffer ??
      (evidence?.kind === "offer" ? evidence.predecessor : evidence?.step.offer);
    const arrival = card?.arrivals?.find((a) => a.step.offer === offer);
    return {
      anchor: id,
      path: path.id,
      target: path.owner,
      offer: arrival?.step.offer,
    };
  }
  const arrival =
    evidence && card?.arrivals?.find((a) => a.step.offer === evidence.step.offer);
  if (!arrival) return;
  return {
    anchor: id,
    offer: arrival.step.offer,
    target:
      evidence.kind === "member" ? evidence.target : arrivalTarget(saved, arrival),
  };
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
  // A reverse grant returns to the edited member that supplied it. The
  // representative arrival can describe the same member before the edit.
  if (
    path?.anchor === id &&
    path.owner.kind === "record" &&
    (path.evidence?.kind === "consequence" || path.inputOffer)
  )
    return {
      anchor: id,
      target: path.owner,
      path: path.id,
      offer: path.inputOffer ?? path.evidence?.step.offer,
    };
  const target = saved.poolVisits?.get(id);
  if (target && (card?.step?.scheduled || !card?.arrivals?.length)) {
    return { anchor: id, target };
  }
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
    if (!selected) return;
    // Several offered levels can share one supplier and card. Prefer the
    // row being followed, or the drawn occurrence for the inspected pool.
    const owner = from?.step && graphReadTarget(saved);
    const occurrence =
      path?.evidence ??
      (owner &&
        card.origins?.find(
          ({ path }) =>
            path.evidence?.step.offer === selected.step.offer &&
            sameTarget(path.owner, owner),
        )?.path.evidence);
    const member =
      occurrence?.kind === "member" &&
      occurrence.step.offer === selected.step.offer &&
      occurrence.target.kind === "record" &&
      selected.target.kind === "record" &&
      occurrence.target.record_key === selected.target.record_key;
    return {
      anchor: id,
      offer: selected.step.offer,
      target: member ? occurrence.target : arrivalTarget(saved, selected),
    };
  }
  if (path?.anchor === id) return { anchor: id, target: path.owner, path: path.id };
}
