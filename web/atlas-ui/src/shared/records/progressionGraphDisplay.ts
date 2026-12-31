import { isScheduledMember, relationUses, subjectId } from "./progressionGraphModel";
import type {
  GraphContents,
  GraphItem,
  GraphModel,
  GraphRelation,
} from "./progressionGraphModel";
import { connectionTreatment } from "./progressionGraphPresentation";
import { routeLevel } from "./progressionAccessPresentation";
import type {
  GraphLayout,
  ProgressionEdge,
  ProgressionNode,
} from "./progressionGraphLayout";

export type DrawnMember = {
  id: string;
  connected?: boolean;
  item: GraphItem;
  relation: GraphRelation;
};
export type DrawnGroup = {
  kind: "group";
  label: string;
  members: DrawnMember[];
  role: "answers" | "providers" | "schedule";
  /** Logical endpoint, even when a schedule supplies the displayed port. */
  endpoint: string;
};
export type DisplayItem = GraphItem | DrawnGroup;
export type DisplayRelation = GraphRelation & {
  group?: DrawnGroup;
  fromRow?: string;
  /** Center of the outgoing slot in logical placement coordinates. */
  fromPort?: number;
};
export type DisplayGraph = {
  items: ReadonlyMap<string, DisplayItem>;
  relations: ReadonlyMap<string, DisplayRelation>;
};

// Compare projected grant semantics. Evidence locations and occurrence IDs
// belong to individual rows and never supply the grouping key.
function grantBucket(item: GraphItem, recipient: GraphItem, edge: GraphRelation) {
  const route = edge.access?.[0];
  if (
    item.kind !== "record" ||
    !item.label ||
    item.decision ||
    item.distinction ||
    item.hiddenInputs ||
    item.qualifications?.length ||
    item.step ||
    (item.origins?.length ?? 0) > 1 ||
    (item.arrivals?.length ?? 0) > 1 ||
    edge.reference ||
    edge.qualified ||
    edge.alternative ||
    edge.direct ||
    edge.leg ||
    edge.distinction ||
    edge.contributions ||
    edge.witnesses?.length ||
    edge.optionRequirements?.length ||
    !edge.accessOnly ||
    edge.access?.length !== 1 ||
    !route?.id ||
    route.path ||
    route.scheduleGroup ||
    (route.kind !== "grant" && route.kind !== "declared_grant") ||
    route.notes?.length ||
    route.section_heading ||
    item.navigation?.record_key !== route.provider ||
    recipient.navigation?.record_key !== route.target ||
    relationUses(edge).length !== 1
  )
    return;
  const { award, mechanism, qualification, route_level: level } = route;
  const declared = route.kind === "declared_grant";
  if (
    declared
      ? mechanism.kind !== "declared_grant"
      : mechanism.kind !== "fixed_grant" && mechanism.kind !== "scheduled_grant"
  )
    return;
  const lane = declared
    ? "declared"
    : mechanism.kind === "fixed_grant"
      ? "fixed"
      : "scheduled";
  if (
    !award ||
    award.condition ||
    award.description ||
    award.spell_class ||
    qualification?.prerequisite_policy !== "applies" ||
    qualification.route_requirements.kind !== "covered" ||
    qualification.normal_entry ||
    qualification.waived_requirements?.length ||
    qualification.entry_evidence?.length ||
    qualification.evidence?.length ||
    route.evidence?.some(
      (e) => e.kind !== "grant" || e.location.record !== route.provider,
    )
  )
    return;
  const { receipt, timing } = award;
  const declaration = receipt.declaration;
  if (
    receipt.role !== "automatic" ||
    receipt.lane !== lane ||
    receipt.target !== route.target ||
    receipt.contributor ||
    receipt.spell ||
    receipt.substitution ||
    (declared && !declaration) ||
    (declaration &&
      (declaration.evaluation !== "on_grant" || declaration.choices?.length)) ||
    (timing.trigger !== "acquisition" && timing.trigger !== "level") ||
    (level && level.kind !== "granted") ||
    (timing.earliest_level === null
      ? !!level || timing.trigger === "level"
      : level?.level !== timing.earliest_level)
  )
    return;
  const title = declared
    ? "Declared grants"
    : lane === "scheduled"
      ? "Scheduled grants"
      : "Grants";
  return {
    label: title + (level ? " · Level " + level.level : ""),
    key: [
      connectionTreatment(edge),
      mechanism.kind,
      timing.trigger,
      timing.earliest_level,
      declaration?.evaluation,
      declaration?.allow_duplicate,
      declaration?.in_memory_only,
      declaration?.reevaluate_on_update,
    ],
  };
}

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
      role: "schedule",
      endpoint: entries[0].relation.source,
      members: entries,
    });
  }
}

/** Only terminal answers and simple grant providers may share a stack. Degree in the simplified drawing alone
 * cannot rule out a second support hidden behind a proven chain. */
export function displayGraph(
  graph: Pick<GraphModel, "anchor" | "comparisonRoots" | "support">,
  contents: GraphContents,
  canvas: GraphContents,
  origin = graph.anchor,
): DisplayGraph {
  // Pruning moves the model anchor to the cut. The original root stays
  // explicit, but the newly terminal cut may now belong in a group.
  const groups = new Map<string, DrawnGroup>();
  const schedules = new Map<string, ScheduledPick[]>();
  const sources = new Map<string, string | undefined>();
  const incoming = new Map<string, string | undefined>();
  for (const { id, source, target } of contents.relations.values()) {
    sources.set(source, sources.has(source) ? undefined : id);
    incoming.set(target, incoming.has(target) ? undefined : id);
  }
  for (const relation of canvas.relations.values()) {
    const { source, target } = relation;
    if (relation.access?.length !== contents.relations.get(relation.id)?.access?.length)
      continue;
    if (
      source !== origin &&
      source !== (graph.support ?? graph.anchor) &&
      !graph.comparisonRoots?.has(source) &&
      !incoming.has(source) &&
      sources.get(source) === relation.id &&
      contents.relations.get(relation.id)?.source === source &&
      contents.relations.get(relation.id)?.target === target
    ) {
      const provider = canvas.items.get(source)!;
      const match = grantBucket(provider, canvas.items.get(target)!, relation);
      if (match) {
        const key = JSON.stringify(["providers", target, ...match.key]);
        const group = groups.get(key) ?? {
          kind: "group",
          role: "providers",
          endpoint: target,
          label: match.label,
          members: [],
        };
        group.members.push({ id: source, item: provider, relation });
        groups.set(key, group);
      }
    }
    if (target === origin || graph.comparisonRoots?.has(target)) continue;
    const item = canvas.items.get(target)!;
    const single = incoming.get(target) === relation.id;
    if (single && item.kind === "condition") {
      const pick = scheduledPick(item, relation);
      if (pick) {
        const entries = schedules.get(pick.key) ?? [];
        entries.push({
          ...pick,
          id: target,
          item,
          relation,
          connected: sources.has(target),
        });
        schedules.set(pick.key, entries);
      }
      continue;
    }
    if (!single || sources.has(target)) continue;
    const match = bucket(item, relation);
    if (!match) continue;
    const id = JSON.stringify(["drawn", ...match.key]);
    const group = groups.get(id) ?? {
      kind: "group",
      role: "answers",
      endpoint: relation.source,
      label: match.label,
      members: [],
    };
    group.members.push({ id: target, item, relation });
    groups.set(id, group);
  }
  groupSchedules(schedules, groups);
  const items = new Map<string, DisplayItem>(canvas.items);
  const relations = new Map<string, DisplayRelation>(canvas.relations);
  const schedulesBySlot = new Map<string, string>();
  for (const [id, group] of groups) {
    if (group.members.length < 3) continue;
    if (group.role !== "schedule") {
      // Separate additions can arrive in any order. Match the alphabetical
      // catalog within one verified level, with a stable tie for homonyms.
      group.members.sort(
        (a, b) => a.item.label.localeCompare(b.item.label) || a.id.localeCompare(b.id),
      );
    }
    for (const { id: member, relation } of group.members) {
      if (group.role === "schedule") schedulesBySlot.set(member, id);
      items.delete(member);
      relations.delete(relation.id);
    }
    items.set(id, group);
    const stem = "stem:" + id;
    relations.set(stem, {
      id: stem,
      source: group.role === "providers" ? id : group.endpoint,
      target: group.role === "providers" ? group.endpoint : id,
      alternative: false,
      group,
    });
  }
  for (const [key, edge] of relations) {
    const source = schedulesBySlot.get(edge.source);
    if (source) relations.set(key, { ...edge, source, fromRow: edge.source });
  }
  return { items, relations };
}

/** Restore exact individual endpoints. A choice stack may itself be fed
 * by a slot in a schedule that remains compact. */
export function separateStacks(
  graph: DisplayGraph,
  separate: (group: DrawnGroup, id: string) => boolean = () => true,
): DisplayGraph | undefined {
  const removed = new Set<string>();
  const items = new Map(graph.items);
  for (const [id, item] of graph.items) {
    if (item.kind !== "group" || !separate(item, id)) continue;
    removed.add(id);
    items.delete(id);
    for (const member of item.members) items.set(member.id, member.item);
  }
  if (!removed.size) return;
  const relations = new Map<string, DisplayRelation>();
  for (const [id, edge] of graph.relations) {
    const fromSlot = edge.fromRow && !removed.has(edge.source);
    if (edge.group && removed.has(groupIdFor(edge))) {
      for (const { relation } of edge.group.members) {
        relations.set(
          relation.id,
          fromSlot
            ? {
                ...relation,
                source: edge.source,
                fromRow: edge.fromRow,
              }
            : relation,
        );
      }
    } else if (edge.fromRow && removed.has(edge.source)) {
      relations.set(id, {
        ...edge,
        source: edge.fromRow,
        fromRow: undefined,
      });
    } else relations.set(id, edge);
  }
  return { items, relations };
}

export function groupIdFor(edge: DisplayRelation) {
  return edge.group?.role === "providers" ? edge.source : edge.target;
}

export function displayedTreatment(edge: DisplayRelation) {
  return connectionTreatment(edge.group?.members[0].relation ?? edge);
}

// Only painted layouts need lookups. Keep the measured members with their
// immutable frame so undo and orientation changes use the right bounds.
const indexes = new WeakMap<
  GraphLayout,
  {
    cards: Map<string, ProgressionNode>;
    connectors: Map<string, ProgressionEdge>;
    groupEdges: Map<string, ProgressionEdge>;
  }
>();

function displayIndex(layout: GraphLayout) {
  const cached = indexes.get(layout);
  if (cached) return cached;
  const cards = new Map<string, ProgressionNode>();
  const connectors = new Map<string, ProgressionEdge>();
  const groupEdges = new Map<string, ProgressionEdge>();
  for (const node of layout.nodes) {
    cards.set(node.id, node);
    if (node.data.kind !== "group") continue;
    for (const { item, id } of node.data.members) {
      const slot = node.size.memberBoxes?.get(id);
      if (slot)
        cards.set(id, {
          id,
          data: item,
          ariaLabel: item.label,
          position: { x: node.position.x + slot.x, y: node.position.y + slot.y },
          size: { width: slot.width, height: slot.height },
        });
    }
  }
  for (const edge of layout.edges) {
    connectors.set(edge.id, edge);
    if (!edge.group) continue;
    groupEdges.set(groupIdFor(edge), edge);
    for (const member of edge.group.members) connectors.set(member.relation.id, edge);
  }
  const index = { cards, connectors, groupEdges };
  indexes.set(layout, index);
  return index;
}

export function drawnCards(layout: GraphLayout) {
  return [...displayIndex(layout).cards.values()].filter(
    (node): node is ProgressionNode & { data: GraphItem } => node.data.kind !== "group",
  );
}

export function displayedCard(layout: GraphLayout, id: string) {
  return displayIndex(layout).cards.get(id);
}

export function displayedConnector(layout: GraphLayout, id: string) {
  return displayIndex(layout).connectors.get(id);
}

export function displayedGroupEdge(layout: GraphLayout, id: string) {
  return displayIndex(layout).groupEdges.get(id);
}
