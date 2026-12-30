import { isScheduledMember, subjectId } from "./progressionGraphModel";
import type {
  GraphContents,
  GraphItem,
  GraphModel,
  GraphRelation,
} from "./progressionGraphModel";
import { connectionTreatment } from "./progressionGraphPresentation";
import { routeLevel } from "./progressionAccessPresentation";
import type { GraphLayout, ProgressionNode } from "./progressionGraphLayout";

export type DrawnMember = {
  connected?: boolean;
  item: GraphItem;
  relation: GraphRelation;
};
export type DrawnGroup = {
  kind: "group";
  label: string;
  members: DrawnMember[];
  /** A schedule keeps individual outgoing ports for its slots. */
  schedule?: true;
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

// The service identifies scheduled picks on the provider's decision page.
// Never infer a schedule from the visible title or from a generic offer limit.
function scheduledPick(item: GraphItem, edge: GraphRelation) {
  const route = edge.access?.[0];
  if (
    item.target?.kind !== "choice" ||
    item.step ||
    item.decision ||
    item.hiddenInputs ||
    item.distinction ||
    item.qualifications?.length ||
    item.optionCount != null ||
    item.level != null ||
    item.rank != null ||
    !item.label ||
    (item.origins?.length ?? 0) > 1 ||
    (item.arrivals?.length ?? 0) > 1 ||
    (item.visitLabel && !item.omitSourceOnCard) ||
    item.offerMaximum == null ||
    !Number.isInteger(item.offerMaximum) ||
    edge.access?.length !== 1 ||
    !edge.accessOnly ||
    edge.reference ||
    edge.qualified ||
    edge.alternative ||
    edge.leg ||
    edge.distinction ||
    edge.contributions ||
    edge.optionRequirements?.length ||
    edge.witnesses ||
    route?.kind !== "build_link" ||
    route.role !== "decision" ||
    !route.scheduleGroup ||
    route.scheduleIndex == null ||
    route.notes?.length ||
    !route.id ||
    (route.path &&
      (route.path.anchor !== edge.source ||
        route.path.witness !== route.id ||
        route.path.via ||
        route.path.evidence))
  )
    return;
  return {
    key: JSON.stringify([
      "schedule",
      edge.source,
      route.path && subjectId(route.path.owner),
      route.scheduleGroup,
    ]),
    label: route.scheduleGroup,
    index: route.scheduleIndex,
    witness: route.id,
  };
}

type ScheduledPick = NonNullable<ReturnType<typeof scheduledPick>> & DrawnMember;

function groupSchedules(
  byOffer: Map<string, ScheduledPick[]>,
  groups: Map<string, DrawnGroup>,
) {
  for (const [key, entries] of byOffer) {
    // Only replace individual cards when a level identifies exactly one slot.
    if (
      entries.length < 3 ||
      new Set(entries.map((e) => e.item.offerMaximum)).size !== entries.length ||
      new Set(entries.map((e) => e.index)).size !== entries.length ||
      new Set(entries.map((e) => e.witness)).size !== entries.length ||
      new Set(entries.map((e) => e.item.label)).size !== entries.length
    )
      continue;
    entries.sort((a, b) => a.index - b.index);
    groups.set(key, {
      kind: "group",
      label: entries[0].label,
      schedule: true,
      members: entries,
    });
  }
}

/** Only terminal answers may share a stack. Scheduled picks keep individual endpoints. Degree in the simplified drawing alone
 * cannot rule out a second support hidden behind a proven chain. */
export function displayGraph(
  graph: Pick<GraphModel, "anchor" | "comparisonRoots">,
  contents: GraphContents,
  canvas: GraphContents,
  origin = graph.anchor,
): DisplayGraph {
  // Pruning moves the model anchor to the cut. The original root stays
  // explicit, but the newly terminal cut may now belong in a group.
  const groups = new Map<string, DrawnGroup>();
  const schedules = new Map<string, ScheduledPick[]>();
  const sources = new Set<string>();
  const incoming = new Map<string, string | undefined>();
  for (const { id, source, target } of contents.relations.values()) {
    sources.add(source);
    incoming.set(target, incoming.has(target) ? undefined : id);
  }
  for (const relation of canvas.relations.values()) {
    const { target } = relation;
    if (target === origin || graph.comparisonRoots?.has(target)) continue;
    const item = canvas.items.get(target)!;
    const single = incoming.get(target) === relation.id;
    if (single && item.kind === "condition") {
      const pick = scheduledPick(item, relation);
      if (pick) {
        const entries = schedules.get(pick.key) ?? [];
        entries.push({ ...pick, item, relation, connected: sources.has(target) });
        schedules.set(pick.key, entries);
      }
      continue;
    }
    if (!single || sources.has(target)) continue;
    const match = bucket(item, relation);
    if (!match) continue;
    const id = JSON.stringify(["drawn", ...match.key]);
    const group = groups.get(id) ?? { kind: "group", label: match.label, members: [] };
    group.members.push({ item, relation });
    groups.set(id, group);
  }
  groupSchedules(schedules, groups);
  const items = new Map<string, DisplayItem>(canvas.items);
  const relations = new Map<string, DisplayRelation>(canvas.relations);
  const representatives = new Map<string, string>();
  for (const [id, group] of groups) {
    if (group.members.length < 3) continue;
    if (!group.schedule) {
      // Separate additions can arrive in any order. Match the alphabetical
      // catalog within one verified level, with a stable tie for homonyms.
      group.members.sort(
        (a, b) =>
          a.item.label.localeCompare(b.item.label) ||
          a.relation.target.localeCompare(b.relation.target),
      );
    }
    for (const { relation } of group.members) {
      const { target } = relation;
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
  return { items, relations };
}

/** Restore exact individual endpoints. A choice stack may itself be fed
 * by a slot in a schedule that remains compact. */
export function separateStacks(
  graph: DisplayGraph,
  separate: (group: DrawnGroup) => boolean = () => true,
): DisplayGraph | undefined {
  const removed = new Set<string>();
  const items = new Map(graph.items);
  for (const [id, item] of graph.items) {
    if (item.kind !== "group" || !separate(item)) continue;
    removed.add(id);
    items.delete(id);
    for (const member of item.members) items.set(member.relation.target, member.item);
  }
  if (!removed.size) return;
  const relations = new Map<string, DisplayRelation>();
  for (const [id, edge] of graph.relations) {
    const fromSlot = edge.fromRow && !removed.has(edge.source);
    if (edge.group && removed.has(edge.target)) {
      for (const { relation } of edge.group.members) {
        relations.set(
          relation.id,
          fromSlot
            ? {
                ...relation,
                source: edge.source,
                fromRow: edge.fromRow,
                fromPort: edge.fromPort,
              }
            : relation,
        );
      }
    } else if (edge.fromRow && removed.has(edge.source)) {
      relations.set(id, {
        ...edge,
        source: edge.fromRow,
        fromRow: undefined,
        fromPort: undefined,
      });
    } else relations.set(id, edge);
  }
  return { items, relations };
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
    const item = graph.items.get(id);
    if (center !== undefined)
      return {
        axis: across || (item?.kind === "group" && item.schedule) ? "x" : "y",
        center,
      };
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

export function displayedCard(
  layout: GraphLayout,
  id: string,
): ProgressionNode | undefined {
  const node = layout.nodes.find(
    (n) =>
      n.id === id ||
      (n.data.kind === "group" && n.data.members.some((m) => m.relation.target === id)),
  );
  if (node?.data.kind !== "group") return node;
  const slot = node.size.memberBoxes?.get(id);
  const member = node.data.members.find((m) => m.relation.target === id);
  if (!slot || !member) return node;
  // Use the individual target even when the stack spans several screens.
  return {
    id,
    data: member.item,
    ariaLabel: member.item.label,
    position: { x: node.position.x + slot.x, y: node.position.y + slot.y },
    size: { width: slot.width, height: slot.height },
  };
}

export function displayedConnector(layout: GraphLayout, id: string) {
  return layout.edges.find(
    (e) => e.id === id || e.group?.members.some((m) => m.relation.id === id),
  );
}
