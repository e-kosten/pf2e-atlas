import { isScheduledMember } from "./progressionGraphModel";
import type {
  GraphContents,
  GraphItem,
  GraphModel,
  GraphRelation,
} from "./progressionGraphModel";
import { connectionTreatment } from "./progressionGraphPresentation";
import { routeLevel } from "./progressionAccessPresentation";
import type { GraphLayout } from "./progressionGraphLayout";

export type GroupHome = {
  relation: string;
  bucket: string;
  placement?: "separate" | "return";
};
export type GroupHomes = ReadonlyMap<string, GroupHome>;
export type DrawnMember = {
  connected?: boolean;
  item: GraphItem;
  relation: GraphRelation;
};
export type DrawnGroup = {
  kind: "group";
  label: string;
  members: DrawnMember[];
};
export type DisplayItem = GraphItem | DrawnGroup;
export type DisplayRelation = GraphRelation & {
  group?: DrawnGroup;
  fromRow?: string;
  toRow?: string;
  fromPort?: RowPort;
  toPort?: RowPort;
};
export type RowPort = { axis: "x" | "y"; center: number };
export type DisplayGraph = {
  homes?: GroupHomes;
  items: ReadonlyMap<string, DisplayItem>;
  relations: ReadonlyMap<string, DisplayRelation>;
};

function bucket(item: GraphItem, edge: GraphRelation) {
  if (
    item.kind !== "record" ||
    item.decision ||
    item.distinction ||
    item.hiddenInputs ||
    item.qualifications?.length ||
    (item.origins?.length ?? 0) > 1 ||
    (item.arrivals?.length ?? 0) > 1 ||
    edge.reference ||
    edge.qualified ||
    edge.alternative ||
    edge.leg ||
    edge.distinction ||
    edge.contributions
  )
    return;

  const individual = edge.access?.[0];
  // A scheduled member's own prerequisites are inspector evidence. They
  // become drawn uses only when the user adds the actual relationship.
  // The offer itself must still be a single unqualified verified step.
  if (
    edge.optionRequirements?.length &&
    (!individual || !isScheduledMember(individual))
  )
    return;
  const direct = edge.witnesses?.[0]?.clause;
  if (
    edge.direct &&
    !edge.access &&
    edge.witnesses?.length === 1 &&
    direct?.body.kind === "record" &&
    direct.body.qualification === "plain" &&
    !direct.link_suffix &&
    !direct.subject_key
  ) {
    return { label: "Required by", key: [edge.source, "dependent"] };
  }
  if (!edge.accessOnly || edge.witnesses || edge.access?.length !== 1) return;
  const route = edge.access[0];
  const path = route.path;
  const proof = path?.evidence;
  // The member's address varies within a single verified offer. Keep that
  // address on the row and use only supplier identity for the collection.
  if (
    path &&
    (proof?.kind !== "member" ||
      path.via ||
      path.inputOffer ||
      proof.qualifications?.length)
  )
    return;
  const scope = [
    edge.source,
    path?.owner,
    proof?.step,
    proof?.predecessor,
    path?.viaOffer,
    path?.label,
  ];
  const level = routeLevel(route) ?? item.level;
  const suffix = level == null ? "" : " · Level " + level;
  if (route.kind === "build_link" && proof?.kind === "member" && !route.notes?.length) {
    return {
      label: level == null ? "Choices" : "Level " + level + " choices",
      key: [...scope, "member", route.role, level],
    };
  }
  if (
    (route.kind === "offer" || route.kind === "grant") &&
    "mechanism" in route &&
    !route.notes?.length &&
    !route.award &&
    !route.qualification &&
    !route.evidence?.length
  ) {
    return {
      label: (route.kind === "offer" ? "Offers" : "Grants") + suffix,
      key: [...scope, route.kind, route.mechanism, route.route_level, level],
    };
  }
}

/** Group only terminal siblings. Degree in the simplified drawing alone
 * cannot rule out a second support hidden behind a proven chain. */
export function displayGraph(
  graph: Pick<GraphModel, "anchor" | "comparisonRoots">,
  contents: GraphContents,
  canvas: GraphContents,
  origin = graph.anchor,
  previous: GroupHomes = new Map(),
): DisplayGraph {
  // Pruning moves the model anchor to the cut. The original root stays
  // explicit, but the newly terminal cut may now belong in a group.
  const keep = new Set([origin, ...(graph.comparisonRoots ?? [])]);
  const incoming = new Map<string, GraphRelation>();
  for (const edge of contents.relations.values()) {
    keep.add(edge.source);
    if (incoming.has(edge.target)) keep.add(edge.target);
    incoming.set(edge.target, edge);
  }
  const groups = new Map<string, DrawnGroup>();
  const homes = new Map<string, GroupHome>();
  for (const relation of canvas.relations.values()) {
    const { target } = relation;
    if (target === origin || graph.comparisonRoots?.has(target)) continue;
    const item = canvas.items.get(target)!;
    const prior = previous.get(target);
    const simple = !keep.has(target) && incoming.get(target)?.id === relation.id;
    // A connected row can only be returned to a previously verified home.
    // A second arrival can add context to an item without changing its original offer.
    if (!simple && prior?.relation !== relation.id) continue;
    const match = bucket(
      simple
        ? item
        : { ...item, arrivals: undefined, origins: undefined, distinction: undefined },
      relation,
    );
    if (!match) continue;
    const id = JSON.stringify(["drawn", ...match.key]);
    const same = prior?.bucket === id && prior.relation === relation.id;
    if (!simple && !same) continue;
    const placement =
      same && (!simple || prior.placement === "separate") ? prior.placement : undefined;
    const home = { relation: relation.id, bucket: id, placement };
    if (same) homes.set(target, home);
    if (placement === "separate" || (!simple && placement !== "return")) continue;
    const group = groups.get(id) ?? { kind: "group", label: match.label, members: [] };
    group.members.push({ item, relation, connected: !simple });
    groups.set(id, group);
  }
  const items = new Map<string, DisplayItem>(canvas.items);
  const relations = new Map<string, DisplayRelation>(canvas.relations);
  const representatives = new Map<string, string>();
  for (const [id, group] of groups) {
    if (group.members.length < 3) continue;
    for (const { relation } of group.members) {
      const { target } = relation;
      if (!homes.has(target))
        homes.set(target, { relation: relation.id, bucket: id, placement: undefined });
      representatives.set(target, id);
      items.delete(target);
      relations.delete(relation.id);
    }
    items.set(id, group);
    const stem = "stem:" + id;
    relations.set(stem, {
      id: stem,
      source: group.members[0].relation.source,
      target: id,
      alternative: false,
      group,
    });
  }
  for (const [key, edge] of relations) {
    const source = representatives.get(edge.source),
      target = representatives.get(edge.target);
    if (!source && !target) continue;
    relations.set(key, {
      ...edge,
      source: source ?? edge.source,
      target: target ?? edge.target,
      fromRow: source ? edge.source : undefined,
      toRow: target ? edge.target : undefined,
    });
  }
  return homes.size ? { items, relations, homes } : { items, relations };
}

/** Attach measured row coordinates in the same logical axes as placement. */
export function locateRowPorts(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, { rows?: ReadonlyMap<string, number> }>,
  across: boolean,
): DisplayGraph {
  if (![...sizes.values()].some((size) => size.rows?.size)) return graph;
  const relations = new Map<string, DisplayRelation>();
  const locate = (id: string, member?: string): RowPort | undefined => {
    const center = sizes.get(id)?.rows?.get(member ?? "");
    if (center !== undefined) return { axis: across ? "x" : "y", center };
  };
  for (const [key, edge] of graph.relations)
    relations.set(key, {
      ...edge,
      fromPort: locate(edge.source, edge.fromRow),
      toPort: locate(edge.target, edge.toRow),
    });
  return { ...graph, relations };
}

export function displayedTreatment(edge: DisplayRelation) {
  return connectionTreatment(edge.group?.members[0].relation ?? edge);
}

export function displayedCard(layout: GraphLayout, id: string) {
  return layout.nodes.find(
    (n) =>
      n.id === id ||
      (n.data.kind === "group" && n.data.members.some((m) => m.relation.target === id)),
  );
}

export function displayedConnector(layout: GraphLayout, id: string) {
  return layout.edges.find(
    (e) => e.id === id || e.group?.members.some((m) => m.relation.id === id),
  );
}
