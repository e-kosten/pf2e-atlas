import { projectVisits, retractPaths } from "./progressionGraphPaths";
import { poolMemberLevel } from "./progressionAccessPresentation";
import { graphSubject } from "./progressionGraphVisit";
export { graphSubject } from "./progressionGraphVisit";
import { rootNavigation } from "./useReferenceReading";
import type { ProgressionTarget } from "../../app/progressionLocation";
import type {
  ProgressionLinkView,
  ProgressionStepView,
  ProgressionChoiceSourceView,
  ProgressionAccessEntryView,
} from "../../generated/atlas";
import type { ProgressionRoute } from "./progressionRoute";
import type {
  ProgressionEntryView,
  ProgressionContributionView,
  ProgressionPrerequisiteBranchView,
  ProgressionRecordIdentityView,
  ProgressionSubjectView,
  ProgressionRequirementView,
  ProgressionView,
  RecordNavigationView,
} from "../../generated/atlas";
import { recordNavigationIdentity } from "./recordNavigationIdentity";
import {
  qualifiedRecord,
  sharedPrerequisite,
  flatPrerequisites,
  requirementChildren,
  walkProgressionRequirements,
} from "./progressionRequirements";

// The selected provider and input can both stay on the canvas while an
// earlier answer changes which choices their joint decision can offer.
type GraphEndpoint = ProgressionSubjectView & { displayKey?: string };
type GraphContribution = ProgressionContributionView & {
  binding?: string;
  provider: GraphEndpoint;
  input: GraphEndpoint;
};

export type Arrival = {
  title?: string;
  maximum?: number;
  qualifications?: string[];
  predecessor?: string;
  step: ProgressionStepView;
  target: ProgressionTarget;
  label: string;
  count?: number;
};
export type GraphItem = {
  // Graph identity is a projection. Reads and navigation always use an exact visit.
  displayKey?: string;
  hiddenInputs?: number;
  step?: ProgressionStepView;
  arrivals?: readonly Arrival[];
  initial?: Arrival;
  sourceLabel?: string;
  distinction?: string;

  spellSearch?: ProgressionSubjectView["spell_search"];
  identity?: ProgressionRecordIdentityView;
  label: string;
  linkLabel?: string;
  kind: ProgressionRequirementView["body"]["kind"] | "decision";
  decision?: GraphContribution;
  rank?: number;
  navigation?: RecordNavigationView;
  level?: number;
  subjectKey?: string;
  target?: ProgressionTarget;
  linkTarget?: ProgressionTarget;
  optionCount?: number;
  qualifications?: string[];
  visitLabel?: string;
  /** Only a source caption can be redundant with a visible connector. */
  visitSource?: string;
  omitSourceOnCard?: boolean;
  offerMaximum?: number;
  // Derived from surviving connectors. A traced source title keeps its
  // own destination, while Follow can return to an exact drawn occurrence.
  placedMembers?: ReadonlyMap<string, string>;
  origins?: readonly {
    source: ProgressionTarget;
    path: GraphPath;
    scheduleGroup?: string;
  }[];
};

/** A path is an occurrence on a connector, not an inferred property of its endpoint. */
export type GraphPath = {
  id: string;
  owner: ProgressionTarget;
  anchor: string;
  witness: string;
  answer?: string;
  label?: string;
  via?: GraphItem;
  viaOffer?: string;
  /** First visual segment of a via path. Both segments edit the same drawn offer. */
  drawnPathId?: string;
  /** A joint result depends on the arrival at its input, not just its provider. */
  inputOffer?: string;
  evidence?: Arrival & { kind: "offer" | "member" | "consequence" };
};
type GraphRoute = ProgressionRoute & {
  path?: GraphPath;
  // Provenance of this exact scheduled witness, independent of presentation.
  scheduleGroup?: string;
  scheduleIndex?: number;
};

export function isScheduledMember(route: GraphRoute) {
  const proof = route.path?.evidence;
  return (
    route.kind === "build_link" && proof?.kind === "member" && !!proof.step.scheduled
  );
}

export type GraphRelation = {
  distinction?: string;
  id: string;
  source: string;
  target: string;
  alternative: boolean;
  qualified?: true;
  direct?: true;
  witnesses?: readonly { id: string; clause: ProgressionRequirementView }[];
  reference?: true;
  accessOnly?: true;
  access?: readonly GraphRoute[];
  /** A drawn occurrence may supply several segments, shared across outcomes. */
  contributions?: readonly DrawnContribution[];
  leg?: "decision" | "input" | "result";
  optionRequirements?: Requirements;
};

export type GraphContents = {
  /** Also reachable through a mandatory path. Keyed by the direct occurrence. */
  indirect?: ReadonlyMap<string, string>;
  items: Map<string, GraphItem>;
  relations: Map<string, GraphRelation>;
  drawnWitnesses?: ReadonlySet<string>;
};

type Requirements = readonly ProgressionRequirementView[];
type DrawnContribution = {
  id: string;
  source: string;
  target: string;
  contribution: GraphContribution;
  route: GraphRoute;
};

type GraphAccess = {
  draw?: DrawnContribution;
  source: string;
  target: string;
  routes: readonly GraphRoute[];
  optionRequirements?: Requirements;
};
export type GraphChoice = {
  id: string;
  label: string;
  item: GraphItem;
  variants?: GraphChoice[];
  distinction?: string;
} & (
  | {
      kind: "prerequisite" | "dependent";
      clause: ProgressionRequirementView;
      group?: ProgressionRequirementView;
      requirementLabel: string;
      qualified?: boolean;
      conditionKey?: string;
      reference?: string;
      alternative?: boolean;
    }
  | {
      kind: "access";
      source: string;
      target: string;
      route: GraphRoute;
      /** Separate qualified actions can share a response row and one answer. */
      action?: ProgressionLinkView;
      alternate?: boolean;
      memberLevel?: number | null;
      read?: RecordNavigationView;
      fromLink?: boolean;
      scheduleGroup?: string;
      scheduleIndex?: number;
      supplier?: ProgressionChoiceSourceView;
      comparison?: GraphItem;
      contribution?: GraphContribution;
      optionRequirements?: Requirements;
    }
);
export type GraphBranchPage = Extract<
  ProgressionView["result"],
  { kind: "prerequisites" | "required_by" | "graph" }
>;

/** Alternate offers are deliberate comparisons. They do not connect to the
 * inspected collection and are never part of its bulk expansion. */
export function isComparison(choice: GraphChoice) {
  return choice.kind === "access" && !!choice.comparison;
}

export type GraphDirection = "up" | "down";
export const graphDirections = ["up", "down"] as const;

export type GraphModel = {
  anchor: string;
  support?: string;
  hidden?: ReadonlyMap<string, HiddenInput>;
  excluded?: ReadonlyMap<string, { source: string; target: string; path: GraphPath }>;
  supports?: ReadonlyMap<string, ReadonlySet<string>>;
  /** Independently drawn origins may share members or be disconnected. */
  comparisonRoots?: ReadonlySet<string>;
  nodes: Map<string, GraphItem>;
  requirements: Map<string, Requirements>;
  access: Map<string, GraphAccess>;
  drawnWitnesses?: ReadonlySet<string>;
};

function recordId(navigation: RecordNavigationView) {
  return `record:${navigation.record_key}`;
}

export function subjectId(subject: ProgressionTarget) {
  const key =
    subject.kind === "record"
      ? "record:" + subject.record_key
      : subject.kind + ":" + subject.key;
  return subject.visit_scope ? JSON.stringify([key, subject.visit_scope]) : key;
}

export function linkedTarget(link: ProgressionLinkView): ProgressionTarget {
  return { ...link.subject, visit_scope: link.visit_scope };
}

export function graphItemId(item: GraphItem): string | undefined {
  if (item.displayKey) return item.displayKey;
  const subject = graphSubject(item);
  if (subject) return subjectId(subject);
}

// A proved witness can refer to a record without being that record.
// Carry its exact occurrence through projection and selective collapse.
type GraphRequirement = ProgressionRequirementView & {
  boundSubject?: { id: string; target: ProgressionTarget };
  referenceId?: string;
  otherInputs?: Input[];
};
type Input = Pick<GraphRequirement, "boundSubject" | "referenceId">;

// Each leaf is still one authored condition. Its input can be visible through
// several paths, including the ordinary record and one or more scoped visits.
function inputs(entry: GraphRequirement): Input[] {
  const { boundSubject, referenceId, otherInputs = [] } = entry;
  return [{ boundSubject, referenceId }, ...otherInputs];
}

function inputId(entry: GraphRequirement, binding: Input) {
  const occurrence = { ...entry, ...binding };
  return referencedRecord(occurrence) ?? requirementSubject(occurrence);
}

function visibleInputs(graph: GraphModel, owner: string, entry: GraphRequirement) {
  const bindings = inputs(entry);
  if (!graph.hidden?.size) return bindings;
  return bindings.filter(
    (binding) => !graph.hidden!.has(occurrenceWitness(owner, { ...entry, ...binding })),
  );
}

function retainInputs(entry: GraphRequirement, bindings: Input[]) {
  const [first, ...otherInputs] = bindings;
  Object.assign(entry, first, { otherInputs });
}

// A newly drawn witness can add an input to a previously drawn clause.
// Clone only on change, so the source proof and earlier graph frames stay intact.
function mergeInputs(clause: GraphRequirement, addition: GraphRequirement) {
  const incoming = new Map(
    [...walkProgressionRequirements([addition])].map((entry) => [entry.path, entry]),
  );
  const changes = new Map<string, Input[]>();
  for (const leaf of walkProgressionRequirements([clause])) {
    const next = incoming.get(leaf.path);
    if (!next) continue;
    if (!(
      "boundSubject" in next ||
      "referenceId" in next ||
      "boundSubject" in leaf ||
      "referenceId" in leaf
    ))
      continue;
    const [input] = inputs(next);
    const id = inputId(next, input);
    if (!id) continue;
    const previous = inputs(leaf);
    if (!previous.some((value) => inputId(leaf, value) === id))
      changes.set(leaf.path, [...previous, input]);
  }
  if (!changes.size) return;
  const merged = structuredClone(clause);
  for (const leaf of walkProgressionRequirements([merged])) {
    const change = changes.get(leaf.path);
    if (change) retainInputs(leaf, change);
  }
  return merged;
}

function referencedRecord(entry: GraphRequirement) {
  if (entry.body.kind !== "record" && entry.navigation)
    return entry.referenceId ?? recordId(entry.navigation);
}

function requirementSubject(entry: GraphRequirement) {
  if (entry.boundSubject) return entry.boundSubject.id;
  if (entry.destination) return subjectId(linkedTarget(entry.destination));
  if (entry.subject_key) return "requirement:" + entry.subject_key;
  if (entry.body.kind === "record" && entry.navigation)
    return recordId(entry.navigation);
}

export function startGraph(
  navigation: RecordNavigationView,
  prerequisites: Requirements,
  label: string,
  level?: number,
  identity?: ProgressionRecordIdentityView,
  metadata?: Pick<
    GraphItem,
    "visitLabel" | "target" | "optionCount" | "qualifications"
  >,
): GraphModel {
  return startGraphForItem(
    {
      kind: "record",
      label,
      navigation,
      level,
      identity,
      rank: identity?.spell_rank,
      ...metadata,
    },
    prerequisites,
  );
}

// Seed once, before the first layout. Only an entire direct child clause
// between two already-present prerequisites can add a connection here.
// Removing it later is an ordinary graph edit, never undone by a probe.
export function seedPrerequisiteChains(
  graph: GraphModel,
  tree: ProgressionRequirementView[],
  branches: readonly ProgressionPrerequisiteBranchView[] | undefined,
) {
  const leaves = flatPrerequisites(tree);
  if (!branches?.length || !leaves || leaves.length < 2) return graph;
  const present = new Map<string, ProgressionRequirementView>();
  const records = new Map<string, string>();
  for (const leaf of leaves) {
    const key = sharedPrerequisite(leaf);
    if (!key) continue;
    present.set(key, leaf);
    if (leaf.navigation) records.set(leaf.navigation.record_key, key);
  }
  const links = new Map<
    string,
    { fact: string; prerequisites: ProgressionRequirementView[] }
  >();
  for (const { record_key, prerequisites } of branches) {
    if (prerequisites.length !== 1) continue;
    const key = records.get(record_key);
    const fact = sharedPrerequisite(prerequisites[0]);
    if (key && fact && present.has(fact) && key !== fact)
      links.set(key, { fact, prerequisites });
  }
  const nodes = new Map(graph.nodes);
  const requirements = new Map(graph.requirements);
  for (const [key, { fact, prerequisites }] of links) {
    const visited = new Set([key]);
    let target = fact;
    while (links.has(target) && !visited.has(target)) {
      visited.add(target);
      target = links.get(target)!.fact;
    }
    if (visited.has(target)) continue;
    const leaf = present.get(key)!;
    const id = recordId(leaf.navigation!);
    if (id === graph.anchor) continue;
    nodes.set(id, {
      kind: "record",
      label: leaf.label,
      optionCount: leaf.option_count,
      navigation: leaf.navigation,
      identity: leaf.identity,
    });
    requirements.set(id, prerequisites);
  }
  return { ...graph, nodes, requirements };
}

export function graphNodeItem(node: GraphEndpoint): GraphItem {
  return {
    displayKey: node.displayKey,
    kind:
      node.subject.kind === "record"
        ? "record"
        : node.subject.kind === "choice" || node.subject.kind === "pool"
          ? "condition"
          : (node.fact?.kind ?? "unavailable"),
    label: node.label,
    spellSearch: node.spell_search,
    target: { ...node.subject, visit_scope: node.visit_scope },
    qualifications: node.qualifications,
    optionCount: node.option_count,
    identity: node.identity,
    rank: node.identity?.spell_rank,
    level: node.level ?? undefined,
    navigation: node.navigation ?? undefined,
    subjectKey: node.subject.kind === "requirement" ? node.subject.key : undefined,
  };
}

export function startGraphForItem(
  item: GraphItem,
  prerequisites: Requirements = [],
): GraphModel {
  const id = graphItemId(item)!;
  return {
    anchor: id,
    nodes: new Map([[id, item]]),
    requirements: new Map(prerequisites.length ? [[id, prerequisites]] : []),
    access: new Map(),
  };
}

function requirementCardKind(entry: ProgressionRequirementView): GraphItem["kind"] {
  if (entry.body.kind === "record" && !entry.navigation) return "unavailable";
  return entry.body.kind;
}

export function graphNodeId(node: GraphEndpoint) {
  return (
    node.displayKey ?? subjectId({ ...node.subject, visit_scope: node.visit_scope })
  );
}

export function junctionId(context: GraphContribution) {
  return JSON.stringify([
    "decision",
    context.decision_id,
    context.group_id,
    graphNodeId(context.provider),
    graphNodeId(context.input),
    ...(context.binding ? [context.binding] : []),
  ]);
}

// Bind only the endpoint this branch was drawn from. A contributed award
// can also be reached through the same record on a different path.
function bindContribution(
  item: GraphItem,
  context: ProgressionContributionView,
  current: ProgressionTarget,
  binding?: string,
): GraphContribution {
  if (current?.kind !== "record" || (!current.visit_scope && !binding)) return context;
  const bind = (node: ProgressionSubjectView) =>
    node.subject.kind === "record" && node.subject.record_key === current.record_key
      ? {
          ...node,
          displayKey: graphItemId(item),
          visit_scope: current.visit_scope,
          option_count: item.optionCount,
        }
      : node;
  return {
    ...context,
    binding,
    provider: bind(context.provider),
    input: bind(context.input),
  };
}

export function contributionSegments(
  source: string,
  target: string,
  context: GraphContribution,
) {
  const input = graphNodeId(context.input);
  const segments: Array<[string, string, NonNullable<GraphRelation["leg"]>]> = [];
  if (context.picks) {
    const decision = junctionId(context);
    segments.push(
      [source, decision, "decision"],
      [input, decision, "input"],
      [decision, target, "result"],
    );
  } else {
    segments.push([input, source, "input"], [source, target, "result"]);
  }
  return segments;
}

function addContribution(
  draw: DrawnContribution,
  items: Map<string, GraphItem>,
  relations: Map<string, GraphRelation>,
) {
  const { source, target, contribution: context, route } = draw;
  const input = graphNodeId(context.input);
  if (!items.has(input)) items.set(input, graphNodeItem(context.input));
  if (context.picks)
    items.set(junctionId(context), {
      kind: "decision",
      label: context.junction,
      decision: context,
    });
  if (context.rank != null && items.get(target)?.rank == null)
    items.set(target, { ...items.get(target)!, rank: context.rank });
  for (const [from, to, leg] of contributionSegments(source, target, context)) {
    const id = contributionEdgeId(from, to, leg);
    const previous = relations.get(id);
    relations.set(id, {
      id,
      source: from,
      target: to,
      leg,
      alternative: false,
      accessOnly: true,
      access: [...(previous?.access ?? []), route],
      contributions: [...(previous?.contributions ?? []), draw],
    });
  }
}

export function contributionEdgeId(from: string, to: string, leg: string) {
  return JSON.stringify(["contribution", from, to, leg]);
}

export function graphContents(graph: GraphModel): GraphContents {
  const items = new Map([[graph.anchor, graph.nodes.get(graph.anchor)!]]);
  for (const id of graph.comparisonRoots ?? []) items.set(id, graph.nodes.get(id)!);
  const relations = new Map<string, GraphRelation>();
  const references: { source: string; target: string }[] = [];
  for (const [owner, entries] of graph.requirements) {
    items.set(owner, graph.nodes.get(owner)!);
    for (const entry of entries) addRequirement(entry, owner, false);

    function visibleRequirement(entry: GraphRequirement): boolean {
      if (!graph.hidden?.size) return true;
      const children = requirementChildren(entry);
      if (children.length) return children.some(visibleRequirement);
      return visibleInputs(graph, owner, entry).length > 0;
    }
    function addRequirement(
      entry: GraphRequirement,
      target: string,
      alternative: boolean,
    ) {
      if (entry.otherInputs?.length && !referencedRecord(entry)) {
        for (const input of inputs(entry))
          addRequirement(
            { ...entry, ...input, otherInputs: undefined },
            target,
            alternative,
          );
        return;
      }
      if (!visibleRequirement(entry)) return;
      const id = requirementItemId(owner, entry);
      if (!items.has(id)) {
        items.set(
          id,
          graph.nodes.get(id) ?? {
            kind: requirementCardKind(entry),
            displayKey: entry.boundSubject?.id,
            target:
              entry.boundSubject?.target ??
              (entry.destination && linkedTarget(entry.destination)),
            optionCount: entry.option_count,
            qualifications: entry.destination?.qualifications,
            identity: entry.identity,
            label: entry.label + (entry.link_suffix ?? ""),
            linkLabel: entry.link_suffix ? entry.label : undefined,
            navigation: entry.navigation ?? undefined,
            subjectKey: entry.subject_key ?? undefined,
          },
        );
      }
      // Several records can reference the same condition-to-dependent edge.
      if (referencedRecord(entry)) {
        for (const input of inputs(entry)) {
          const source = referencedRecord({ ...entry, ...input });
          if (source && source !== owner) references.push({ source, target: id });
        }
      }
      if (id !== target) {
        // Only direct record prerequisites share a connector with routes. Keep
        // every other occurrence at its own exact position in the expression.
        const witness = occurrenceWitness(owner, entry);
        const qualified = qualifiedRecord(entry);
        const direct = target === owner && directRecord(entry) === id;
        const edge = direct ? connectorKey(id, target) : witness;
        relations.set(edge, {
          id: edge,
          source: id,
          target,
          alternative,
          qualified: qualified || undefined,
          direct: direct || undefined,
          witnesses: [
            ...(relations.get(edge)?.witnesses ?? []),
            { id: witness, clause: entry },
          ],
        });
      }
      for (const child of requirementChildren(entry))
        addRequirement(child, id, entry.body.kind === "any_of");
    }
  }
  for (const [
    key,
    { source, target, routes, optionRequirements, draw },
  ] of graph.access) {
    for (const id of [source, target]) {
      const record = graph.nodes.get(id);
      if (record && !items.has(id)) items.set(id, record);
    }
    if (draw) {
      addContribution(draw, items, relations);
      continue;
    }
    const relation = relations.get(key) ?? {
      source,
      target,
      alternative: false,
      accessOnly: true as const,
      reference: routes.every(({ kind }) => kind === "reference")
        ? (true as const)
        : undefined,
    };
    relations.set(key, {
      ...relation,
      id: key,
      access: routes,
      optionRequirements,
    });
  }
  insertIntermediates(items, relations);
  // When the referenced record is visible in its own right, link it to each
  // qualified occurrence without turning the record into proof of that condition.
  for (const { source, target } of references) {
    const id = connectorKey(source, target, true);
    // After collapsing a branch the old anchor may survive solely as a
    // referenced record. Only remount a card that survived pruning.
    const retained = graph.nodes.get(source);
    if (retained && !items.has(source)) items.set(source, retained);
    if (!items.has(source) || relations.has(id)) continue;
    relations.set(id, { id, source, target, alternative: false, reference: true });
  }
  // Derive comparison labels from surviving edges so removal never leaves
  // a shared card marked with a path that has just been disconnected.
  const labels = new Map<string, Set<string>>();
  const sourceInPath = new Set<string>();
  for (const edge of relations.values()) {
    const source = items.get(edge.source);
    // A choice or pool carries its provider to its members. The drawn
    // parent already identifies that provider, even when the provider
    // itself is outside the drawing. References do not establish access.
    const provider = items.get(edge.target)?.visitSource;
    if (
      provider &&
      !edge.reference &&
      (edge.source === provider ||
        (edge.access?.length && source?.visitSource === provider))
    )
      sourceInPath.add(edge.target);
    const owner = source && graphSubject(source);
    for (const route of edge.access ?? []) {
      // A reverse grant can draw a scoped record before its choice. Keep the
      // existing card when the same purpose and member are verified from the
      // pool, including a second supplier joining the pool later.
      const member = route.path?.evidence;
      if (
        source &&
        member?.kind === "member" &&
        member.target.kind === "record" &&
        member.target.visit_scope
      ) {
        const alias = selectionCard(
          member.target.record_key,
          member.step,
          route.path?.owner.kind === "pool" ? "pool" : "decision",
        );
        if (alias && alias !== edge.target) {
          const pool = items.get(edge.source)!;
          const placedMembers = new Map(pool.placedMembers);
          placedMembers.set(alias, edge.target);
          items.set(edge.source, { ...pool, placedMembers });
        }
      }
      // A contribution without a junction also has an input → provider
      // segment. Its label belongs to the result, never the shared source.
      if (route.path?.anchor === edge.target) continue;
      const card = items.get(edge.target);
      if (card && owner && route.path)
        items.set(edge.target, {
          ...card,
          origins: [
            ...(card.origins ?? []),
            { source: owner, path: route.path, scheduleGroup: route.scheduleGroup },
          ],
        });
      if (!route.path?.label) continue;
      const contexts = labels.get(edge.target) ?? new Set<string>();
      contexts.add(route.path.label);
      labels.set(edge.target, contexts);
    }
  }
  for (const [id, contexts] of labels) {
    const card = items.get(id);
    if (card && !card.visitLabel)
      items.set(id, {
        ...card,
        visitLabel:
          contexts.size > 2 ? contexts.size + " paths" : [...contexts].join(" · "),
      });
  }
  // Scoped copies with identical captions still need their sources for
  // comparison. Recompute after pruning so the remaining card updates.
  const unique = new Map<string, string | undefined>();
  for (const [id, item] of items) {
    const subject = graphSubject(item);
    if (!subject) continue;
    const key = JSON.stringify([
      subjectId({ ...subject, visit_scope: undefined }),
      item.label,
      item.offerMaximum,
    ]);
    unique.set(key, unique.has(key) ? undefined : id);
  }
  for (const id of unique.values()) {
    if (!id) continue;
    const item = items.get(id)!;
    if (sourceInPath.has(id)) items.set(id, { ...item, omitSourceOnCard: true });
  }
  for (const { owner } of graph.hidden?.values() ?? []) {
    const item = items.get(owner);
    if (item) items.set(owner, { ...item, hiddenInputs: (item.hiddenInputs ?? 0) + 1 });
  }
  projectVisits({ items, relations });
  return { items, relations, drawnWitnesses: graph.drawnWitnesses };
}

export function connectorKey(source: string, target: string, reference = false) {
  return JSON.stringify([reference ? "reference" : "direct", source, target]);
}

function entryItem(
  entry: ProgressionEntryView | ProgressionAccessEntryView,
): GraphItem {
  return {
    kind: "record",
    label: entry.title,
    target: {
      kind: "record",
      record_key: entry.navigation.record_key,
      visit_scope: "visit_scope" in entry ? entry.visit_scope : undefined,
    },
    optionCount: entry.option_count,
    qualifications: entry.qualifications,
    identity: entry.identity,
    rank: entry.identity?.spell_rank,
    navigation: entry.navigation,
    level: entry.level ?? undefined,
  };
}

// A pool membership provides a precise route back to an ordinary record.
// Independent slots and named decisions can carry different consequences.
export function selectionCard(
  record: string,
  step: ProgressionStepView | undefined,
  role: ProgressionLinkView["role"] | undefined,
) {
  // A scheduled pick is a distinct occasion, but its feat is shared.
  // Each drawn edge retains its own scoped visit.
  if (step?.scheduled || (role === "pool" && !step?.independent))
    return subjectId({ kind: "record", record_key: record });
  if (step) return JSON.stringify(["selection", step.purpose, record]);
}
export function intermediate(step?: ProgressionStepView): GraphItem | undefined {
  const via = step?.via;
  if (via)
    return {
      kind: "record",
      label: via.title,
      level: via.level,
      navigation: via.navigation,
      identity: via.identity,
    };
}

// Keep the source action atomic while exposing both real legs on the
// canvas. Other grants of the same feature retain independent evidence.
function insertIntermediates(
  items: GraphContents["items"],
  relations: GraphContents["relations"],
) {
  const add = (source: string, target: string, route: GraphRoute) => {
    const id = connectorKey(source, target);
    const current = relations.get(id) ?? {
      id,
      source,
      target,
      alternative: false,
      accessOnly: true,
    };
    relations.set(id, { ...current, access: [...(current.access ?? []), route] });
  };
  for (const [id, edge] of [...relations]) {
    if (!edge.access?.some((r) => r.path?.via)) continue;
    const keep = edge.access.filter((route) => {
      const path = route.path;
      const via = path?.via;
      if (!path || !via || !path.evidence) return true;
      const middle = graphItemId(via)!;
      if (middle === edge.target || middle === edge.source) return true;
      if (!items.has(middle)) items.set(middle, via);
      add(edge.source, middle, {
        ...route,
        path: {
          ...path,
          id: path.id + "/via",
          drawnPathId: path.id,
          via: undefined,
          evidence: undefined,
          viaOffer: path.evidence.step.offer,
        },
      });
      add(middle, edge.target, route);
      return false;
    });
    if (keep.length) relations.set(id, { ...edge, access: keep });
    else if (edge.accessOnly) relations.delete(id);
    else relations.set(id, { ...edge, access: undefined });
  }
}

export function poolCard(step: ProgressionStepView, subject: ProgressionTarget) {
  // Match the class schedule's lightweight link before any group is loaded.
  if (step.scheduled) return subjectId({ ...subject, visit_scope: undefined });
  return "pool/" + step.pool;
}

export function isSpellAdvancement(route: ProgressionRoute) {
  return (
    route.kind === "effect" &&
    route.outcome.effect.kind === "advancement" &&
    route.outcome.effect.value.kind === "spell"
  );
}

export function linkItem(link: ProgressionLinkView): GraphItem {
  const target = linkedTarget(link);
  return {
    kind: target.kind === "record" ? "record" : "condition",
    target,
    label:
      link.step?.spell?.graph?.label ??
      (link.step?.spell
        ? [
            link.step.spell.scheduled_level != null
              ? "Level " + link.step.spell.scheduled_level
              : undefined,
            link.step.spell.summary,
          ]
            .filter(Boolean)
            .join(" · ")
        : link.title),
    displayKey:
      link.step && target.kind !== "record"
        ? poolCard(link.step, link.subject)
        : link.proposition
          ? "fact/" + link.proposition
          : undefined,
    step: link.step,
    offerMaximum: link.offer_maximum,
    navigation:
      target.kind === "record" ? rootNavigation(target.record_key) : undefined,
    optionCount: link.step?.spell ? link.step.spell.graph?.onward : link.option_count,
    qualifications: link.qualifications,
  };
}

/** The overview's target names the evaluated offer. A neutral source is
 * explicitly provided by the service and never obtained by dropping scope. */
export function graphAnchor(item: GraphItem, anchor?: ProgressionLinkView) {
  if (!anchor) return item;
  return {
    ...item,
    ...linkItem(anchor),
    navigation: item.navigation,
    visitLabel: anchor.offer_maximum == null ? anchor.qualifications?.[0] : undefined,
  };
}

type GraphOffer = {
  arrival?: Arrival;
  providerLabel?: string;
  owner: ProgressionTarget;
  label?: string;
};

export function requirementItemId(owner: string, entry: ProgressionRequirementView) {
  return requirementSubject(entry) ?? JSON.stringify([owner, entry.path]);
}

export function witnessId(owner: string, path: string) {
  return JSON.stringify(["requirement", owner, path]);
}

function occurrenceWitness(owner: string, entry: GraphRequirement) {
  return entry.boundSubject?.target.visit_scope
    ? JSON.stringify([
        "requirement",
        owner,
        entry.path,
        subjectId(entry.boundSubject.target),
      ])
    : witnessId(owner, entry.path);
}

// The service wraps independent authored clauses in this presentation-only group.
export const independentPrerequisitePath = "/requirements";
function independentClauses(requirements: Requirements) {
  const group =
    requirements.length === 1 &&
    requirements[0].body.kind === "all_of" &&
    requirements[0].path === independentPrerequisitePath
      ? requirements[0]
      : undefined;
  return { group, clauses: group ? requirementChildren(group) : requirements };
}

function prerequisiteChoice(
  item: GraphItem,
  clause: ProgressionRequirementView,
  entry: ProgressionRequirementView,
  kind: "prerequisite" | "dependent",
  group?: ProgressionRequirementView,
  qualified?: boolean,
): GraphChoice {
  const owner = graphItemId(item)!;
  const witness = occurrenceWitness(owner, entry);
  return {
    id: witness,
    kind,
    label:
      kind === "prerequisite" ? clause.label + (clause.link_suffix ?? "") : item.label,
    item,
    clause,
    group,
    requirementLabel: entry.label + (entry.link_suffix ?? ""),
    qualified,
  };
}

type PrerequisiteLookup = (owner: string) => ProgressionRequirementView[] | undefined;

// Reverse pages carry the authored witnesses without the root's overlap proof.
// Reuse that proof only for the identical occurrence in this generation.
function dependentRequirements(
  entry: ProgressionEntryView,
  lookup?: PrerequisiteLookup,
) {
  const known = lookup?.(entry.navigation.record_key);
  if (!known || entry.witnesses.some((w) => w.alternative)) return entry.requirements;
  const evidence = flatPrerequisites(known);
  const actual = flatPrerequisites(entry.requirements);
  if (!evidence || !actual || evidence.length !== actual.length)
    return entry.requirements;
  const same = actual.every((leaf, i) => {
    const proof = evidence[i];
    return (
      leaf.path === proof.path &&
      leaf.body.kind === proof.body.kind &&
      leaf.link_suffix === proof.link_suffix &&
      leaf.subject_key === proof.subject_key &&
      (leaf.body.kind !== "record" ||
        (proof.body.kind === "record" &&
          leaf.body.record_key === proof.body.record_key &&
          leaf.body.qualification === proof.body.qualification)) &&
      recordNavigationIdentity(leaf.navigation?.record_key ?? null, leaf.navigation) ===
        recordNavigationIdentity(proof.navigation?.record_key ?? null, proof.navigation)
    );
  });
  return same ? known : entry.requirements;
}

function* dependentChoices(
  parent: GraphItem,
  entry: ProgressionEntryView,
  lookup?: PrerequisiteLookup,
) {
  const source = graphItemId(parent)!;
  const item = entryItem(entry);
  const owner = graphItemId(item)!;
  if (owner === source) return;
  // A reverse page proves a particular occurrence of the requirement. Keep
  // the exact source binding on that leaf, including inside an alternative.
  const selected = graphSubject(parent);
  const paths = new Map(entry.witnesses.map((witness) => [witness.path, witness]));
  let tree = dependentRequirements(entry, lookup);
  if (selected?.visit_scope) {
    tree = structuredClone(tree);
    for (const leaf of walkProgressionRequirements(tree)) {
      // A pool visit can use the ordinary record card. Bind only when
      // the input changes, so both ends identify the same prerequisite.
      if (!paths.has(leaf.path) || requirementSubject(leaf) === source) continue;
      if (
        (selected.kind === "record" &&
          leaf.body.kind === "record" &&
          selected.record_key === leaf.navigation?.record_key) ||
        (selected.kind === "requirement" && selected.key === leaf.subject_key)
      ) {
        Object.assign(leaf, { boundSubject: { id: source, target: selected } });
      } else if (
        selected.kind === "record" &&
        leaf.navigation?.record_key === selected.record_key
      ) {
        Object.assign(leaf, { referenceId: source });
      }
    }
  }
  const { group, clauses } = independentClauses(tree);
  function* visit(
    node: ProgressionRequirementView,
    clause: ProgressionRequirementView,
  ): Generator<GraphChoice> {
    if (
      paths.has(node.path) &&
      (requirementSubject(node) === source || referencedRecord(node) === source)
    ) {
      const qualified = requirementSubject(node) !== source || qualifiedRecord(node);
      const choice = prerequisiteChoice(
        item,
        clause,
        node,
        "dependent",
        group,
        qualified,
      );
      if (choice.kind === "dependent" && qualified) {
        choice.conditionKey = node.subject_key;
        if (referencedRecord(node) === source)
          choice.reference = connectorKey(source, requirementItemId(owner, node), true);
        choice.alternative = paths.get(node.path)?.alternative;
      }
      yield choice;
    }
    for (const child of requirementChildren(node)) yield* visit(child, clause);
  }
  for (const clause of clauses) yield* visit(clause, clause);
}

export function* branchChoices(
  item: GraphItem,
  view: GraphBranchPage,
  lookup?: PrerequisiteLookup,
  offer?: GraphOffer,
): Generator<GraphChoice> {
  const ownerId = graphItemId(item);
  if (!ownerId) return;
  const id: string = ownerId;
  const access = (
    neighbor: GraphItem,
    route: ProgressionRoute,
    incoming: boolean,
    {
      optionRequirements,
      joint,
      action,
      answer,
      step,
      counted,
    }: {
      optionRequirements?: Requirements;
      joint?: ProgressionContributionView;
      action?: ProgressionLinkView;
      answer?: string;
      step?: ProgressionStepView;
      counted?: boolean;
    },
  ): Extract<GraphChoice, { kind: "access" }> => {
    const other = graphItemId(neighbor)!;
    const owner = offer?.owner ?? graphSubject(item)!;
    const ownerKey = subjectId(owner);
    const binding = !incoming && ownerKey !== id ? ownerKey : undefined;
    const contribution = joint && bindContribution(item, joint, owner, binding);
    const source = contribution
      ? graphNodeId(contribution.provider)
      : incoming
        ? other
        : id;
    const target = incoming ? id : other;
    const supplied = !incoming && action?.subject.kind !== "record" && action?.step;
    const member = answer && step && !incoming ? step : undefined;
    const prior = offer?.arrival;
    const next = graphSubject(neighbor);
    const reverse =
      incoming && (action?.role === "decision" || action?.role === "pool");
    const scopedGrant =
      !incoming &&
      !contribution &&
      route.kind === "effect" &&
      next?.kind === "requirement" &&
      next.visit_scope;
    const proof =
      supplied ||
      member ||
      (reverse && action?.step) ||
      (!incoming && (action || scopedGrant) && prior?.step);
    const evidence: GraphPath["evidence"] =
      proof && proof.offer && next
        ? {
            step: proof,
            title: reverse ? item.label : neighbor.label,
            maximum: reverse ? item.offerMaximum : neighbor.offerMaximum,
            qualifications: reverse ? item.qualifications : neighbor.qualifications,
            predecessor: supplied
              ? prior?.step.offer || member?.offer || undefined
              : undefined,
            kind: supplied ? "offer" : member || reverse ? "member" : "consequence",
            label:
              proof.spell?.graph?.provider ??
              (proof.scheduled && (member || reverse)
                ? reverse
                  ? neighbor.label
                  : (offer?.providerLabel ?? item.label)
                : supplied
                  ? (prior?.label ?? item.label)
                  : (prior?.label ??
                    offer?.providerLabel ??
                    item.sourceLabel ??
                    item.label)),
            target: reverse ? owner : next,
            count: reverse
              ? item.optionCount
              : (neighbor.optionCount ?? (counted ? 0 : undefined)),
          }
        : undefined;
    const bound =
      !!evidence ||
      reverse ||
      (!incoming &&
        ((answer && owner.kind !== "record") || offer?.label || action || binding));
    // A level filter can hide a sibling archetype offer. Its occurrence ID
    // stays the same on either side of the edge even when only one is visible.
    const witness =
      (member || reverse) &&
      route.kind === "offer" &&
      route.mechanism.kind === "archetype_feat"
        ? route.id
        : (action?.witness ?? route.id);
    // For a scoped grant the endpoints already identify the exact path,
    // including edits. Its reverse read can precede the membership proof.
    // An ordinary scheduled member and its reverse source carry distinct
    // link witnesses. Their common identity is the pick offer and member.
    const occurrence = scopedGrant
      ? JSON.stringify([source, target, route.id])
      : evidence
        ? JSON.stringify([
            source,
            target,
            evidence.step.offer,
            evidence.kind,
            evidence.step.scheduled &&
            evidence.kind === "member" &&
            !evidence.step.scheduled.archetype
              ? evidence.step.offer
              : witness,
            ...(evidence.predecessor ? [evidence.predecessor] : []),
          ])
        : contribution
          ? JSON.stringify([source, junctionId(contribution), target, route.id])
          : binding && (!answer || owner.kind === "record")
            ? JSON.stringify([source, target, route.id, binding, witness])
            : JSON.stringify([source, target, route.id]);
    const path: GraphPath | undefined = bound
      ? {
          id: occurrence,
          evidence,
          via: supplied && !prior && !answer ? intermediate(supplied) : undefined,
          owner: reverse && next ? next : owner,
          anchor: reverse ? source : id,
          witness,
          answer: reverse && owner.kind === "record" ? owner.record_key : answer,
          label: offer?.label,
          inputOffer: contribution ? prior?.step.offer : undefined,
        }
      : undefined;
    return {
      id: occurrence,
      contribution,
      action,
      kind: "access",
      item: neighbor,
      label: neighbor.label,
      source,
      target,
      route: path ? { ...route, path } : route,
      optionRequirements,
    };
  };
  function* entryChoices(
    entry: ProgressionEntryView | ProgressionAccessEntryView,
    incoming: boolean,
    step?: ProgressionStepView,
  ) {
    const parent = graphSubject(item);
    const routes = entry.routes ?? [];
    // A verified membership is complete without an access provider. The
    // response row supplies its identity and record destination. Keep this
    // relationship distinct from grants and access via a particular offer.
    const member =
      "id" in entry && parent && parent.kind !== "record" ? entry : undefined;
    const memberLevel =
      member &&
      (parent?.kind === "choice" && !step?.scheduled ? null : poolMemberLevel(member));
    const options = entry.actions?.length ? entry.actions : [undefined];
    for (const action of options) {
      const next = entryItem(entry);
      if (action) {
        next.target = linkedTarget(action);
        next.optionCount =
          action.option_count ??
          (options.length === 1 ? entry.option_count : undefined);
        if (action.subject.kind !== "record") {
          // The row reads the candidate. The card represents the destination,
          // e.g. Elf opens Elf feats without a separate Elf record hop.
          Object.assign(next, linkItem(action), {
            label: action.title,
            identity: undefined,
            level: undefined,
            rank: undefined,
          });
        }
      }
      if (
        !incoming &&
        next.target?.kind === "record" &&
        (step?.independent || next.target.visit_scope)
      ) {
        const projected = selectionCard(next.target.record_key, step, action?.role);
        next.displayKey =
          projected && (item.placedMembers?.get(projected) ?? projected);
        next.sourceLabel = offer?.providerLabel ?? item.sourceLabel ?? item.label;
      }
      if (graphItemId(next) === id) continue;
      if (next.target?.visit_scope) {
        if (options.length > 1) next.visitLabel = action?.title;
        else if (offer?.label) next.visitLabel = offer.label;
        else if (item.visitLabel) {
          next.visitLabel = item.visitLabel;
          next.visitSource = item.visitSource;
        } else {
          next.visitLabel = "Through " + item.label;
          next.visitSource = id;
        }
      }
      const evidence = action?.witness ?? member?.id;
      const matching: readonly ProgressionRoute[] =
        !routes.length && evidence
          ? [
              {
                kind: "build_link",
                role: action?.role ?? "membership",
                id: evidence,
                label: "Member",
                level: null,
                evidence: null,
              },
            ]
          : options.length > 1
            ? routes.filter((r) => r.id === action?.witness)
            : routes;
      for (const route of matching) {
        const notes = [
          ...new Set([
            ...(route.notes ?? []),
            ...(entry.qualifications ?? []),
            ...(action?.qualifications ?? []),
          ]),
        ];
        const choice = access(
          next,
          notes.length ? { ...route, notes } : route,
          incoming,
          {
            optionRequirements: incoming
              ? undefined
              : Array.isArray(entry.requirements)
                ? entry.requirements
                : entry.requirements.kind === "included"
                  ? entry.requirements.tree
                  : undefined,
            action,
            answer: entry.navigation.record_key,
            step,
            counted:
              view.kind === "graph" &&
              !!view.page.decisions?.direct_options?.member_counts_complete,
          },
        );
        yield {
          ...choice,
          label: entry.title,
          read: entry.navigation,
          alternate: options.length > 1,
          memberLevel,
        };
      }
    }
  }
  function* routes(entries: ProgressionEntryView[], incoming: boolean) {
    for (const record of entries) {
      if (graphItemId(entryItem(record)) === id) continue;
      if (!incoming) yield* dependentChoices(item, record, lookup);
      yield* entryChoices(record, incoming);
    }
  }
  switch (view.kind) {
    case "graph": {
      const incoming = view.direction === "incoming";
      const decisions = view.page.decisions;
      const scheduled = new Map(
        Object.entries(decisions?.scheduled ?? {}).flatMap(([title, links]) =>
          links.map((link, index) => [link, { title, index }] as const),
        ),
      );
      for (const link of [
        ...(view.page.facts ?? []),
        ...(decisions?.facts ?? []),
        ...(decisions?.choices ?? []),
        ...scheduled.keys(),
      ]) {
        // The picker also offers Search for ranks without a drawable path.
        if (!incoming && link.step?.spell?.graph?.onward === 0) continue;
        const origins =
          incoming && !link.step
            ? item.origins?.filter(
                ({ source, path }) =>
                  path.witness === link.witness &&
                  subjectId({ ...source, visit_scope: undefined }) ===
                    subjectId(link.subject) &&
                  (source.kind !== "record" ||
                    !link.visit_scope ||
                    link.visit_scope === path.owner.visit_scope),
              )
            : undefined;
        const origin = origins?.length === 1 ? origins[0] : undefined;
        const target = origin?.source ?? linkedTarget(link);
        if (subjectId(target) === id) continue;
        const role = link.role;
        if (
          role !== "decision" &&
          role !== "pool" &&
          role !== "provider" &&
          role !== "fact" &&
          role !== "contribution" &&
          role !== "reference"
        )
          continue;
        const label = {
          decision: "Choice",
          provider: "Available through",
          pool: "Collection",

          fact: "Character fact",
          contribution: "Contributes toward",
          reference: "Referenced record",
        }[role];
        const next: GraphItem = {
          ...linkItem(link),
          // Only an offer owns its rules. Notes on individual connections
          // stay on the edge when another path reaches the same record.
          qualifications: link.step ? link.qualifications : undefined,
          target,
          linkTarget: linkedTarget(link),
        };
        if (graphItemId(next) === id) continue;
        const reverseRank = incoming ? link.step?.spell?.graph : undefined;
        if (link.step)
          next.sourceLabel =
            reverseRank?.provider ?? (incoming ? item.sourceLabel : item.label);
        const route: ProgressionRoute = {
          kind: role === "reference" ? "reference" : "build_link",
          role,
          id: link.witness,
          label,
          notes: link.qualifications,
          level: null,
          evidence: null,
        };
        if (target.visit_scope) {
          if (reverseRank && link.step) {
            next.visitLabel = "Through " + reverseRank.provider;
            next.visitSource = subjectId({
              kind: "record",
              record_key: link.step.provider,
            });
          } else {
            next.visitLabel = incoming ? item.visitLabel : "Through " + item.label;
            next.visitSource = incoming ? item.visitSource : id;
          }
        }
        const receipts = incoming ? link.step?.member_routes : undefined;
        if (receipts?.length) {
          for (const receipt of receipts)
            yield access(next, receipt, true, { action: link });
          continue;
        }
        const relation = access(next, route, incoming, { action: link });
        const schedule = scheduled.get(link);
        if (
          schedule &&
          !incoming &&
          role === "decision" &&
          link.subject.kind === "choice"
        ) {
          relation.scheduleGroup = schedule.title;
          relation.scheduleIndex = schedule.index;
        }
        if (origin) {
          relation.id = origin.path.id;
          relation.route = { ...route, path: origin.path };
        }
        yield relation;
      }
      for (const entry of decisions?.direct_options?.entries ?? [])
        yield* entryChoices(entry, false, decisions?.direct_options?.step);
      for (const { neighbor, route, contribution } of [
        ...view.page.links,
        ...(view.page.contributions ?? []),
      ]) {
        // Spell advancement describes the source. Its navigable destinations
        // are the named awards, rank choices and separate list access.
        if (!incoming && isSpellAdvancement(route)) continue;
        const next = graphNodeItem(neighbor);
        // The card can represent several visits. A grant returns to its
        // supplying occurrence, even when that is not the displayed visit.
        const origin =
          incoming && neighbor.visit_scope && !contribution
            ? item.origins?.find(
                ({ path }) =>
                  path.witness === route.id &&
                  subjectId(path.owner) === graphNodeId(neighbor),
              )?.path
            : undefined;
        if (origin) next.displayKey = origin.anchor;
        if (graphItemId(next) === id) continue;
        if (
          !incoming &&
          neighbor.visit_scope &&
          neighbor.subject.kind === "requirement"
        ) {
          next.visitLabel = "Through " + item.label;
          next.visitSource = id;
        }
        const link = access(next, route, incoming, { joint: contribution });
        if (origin) {
          link.id = origin.id;
          link.route = { ...route, path: origin };
        }
        yield { ...link, fromLink: true };
      }
      for (const record of view.page.dependents)
        yield* dependentChoices(item, record, lookup);
      yield* routes(view.page.record_routes ?? [], view.direction === "incoming");
      break;
    }
    case "required_by":
      for (const record of view.page.entries)
        yield* dependentChoices(item, record, lookup);
      break;
    case "prerequisites": {
      const { group, clauses } = independentClauses(view.prerequisites);
      for (const entry of clauses)
        yield prerequisiteChoice(item, entry, entry, "prerequisite", group);
      break;
    }
  }
}

// An open grant has no outgoing skill list. Keep only concrete paths already
// drawn from a reverse lookup, including their exact evidence and route IDs.
export function retainFocusedGrants(
  graph: GraphContents,
  source: string,
  choices: Map<string, GraphChoice>,
) {
  for (const edge of graph.relations.values()) {
    if (edge.source !== source || !edge.access) continue;
    const item = graph.items.get(edge.target);
    if (!item) continue;
    for (const route of edge.access) {
      if (route.kind !== "effect" || route.outcome.effect.kind !== "proficiency")
        continue;
      const id = route.path?.id ?? JSON.stringify([source, edge.target, route.id]);
      if (!choices.has(id))
        choices.set(id, {
          id,
          kind: "access",
          item,
          label: item.label,
          source,
          target: edge.target,
          route,
          fromLink: true,
        });
    }
  }
}

// A reverse read describes the ordinary witness. Reuse its exact drawn
// visit instead of offering that same path again on a second input card.
function contributionWitness(c: DrawnContribution) {
  return JSON.stringify([
    c.contribution.decision_id,
    c.contribution.group_id,
    c.contribution.provider.subject,
    c.contribution.input.subject,
    c.target,
    c.route.id,
  ]);
}

// An inspector can open on the contributor, on either endpoint, or on a
// local decision. Drawn routes remain usable during a slow first read.
export function retainContributions(
  graph: GraphContents,
  subject: string,
  direction: GraphDirection,
  choices: Map<string, GraphChoice>,
  owner = subject,
) {
  const defaults = new Map<string, string>();
  for (const choice of choices.values()) {
    if (choice.kind !== "access" || !choice.contribution) continue;
    const { contribution } = choice;
    if (!contribution.input.visit_scope && !contribution.provider.visit_scope)
      defaults.set(contributionWitness({ ...choice, contribution }), choice.id);
  }
  const placed = new Set<string>();
  const replaced = new Set<string>();
  for (const edge of graph.relations.values()) {
    if (edge.leg !== "result") continue;
    for (const draw of edge.contributions ?? []) {
      const { source, target, contribution } = draw;
      if (
        direction === "up"
          ? target !== subject
          : source !== subject &&
            graphNodeId(contribution.input) !== subject &&
            edge.source !== subject
      )
        continue;
      // Only the matching evaluated branch can supply retained answers.
      // The decision junction has its own exact identity. On the result's
      // reverse page each drawn path is an independent source to inspect.
      const path = draw.route.path;
      if (
        direction === "down" &&
        (source === subject || graphNodeId(contribution.input) === subject) &&
        (path ? subjectId(path.owner) !== owner : owner !== subject)
      )
        continue;
      placed.add(draw.id);
      if (choices.has(draw.id)) continue;
      const ordinary = defaults.get(contributionWitness(draw));
      if (ordinary) replaced.add(ordinary);
      const item = graph.items.get(direction === "up" ? source : target)!;
      choices.set(draw.id, {
        ...draw,
        kind: "access",
        item:
          direction === "up" && path?.anchor === source
            ? { ...item, linkTarget: path.owner }
            : item,
        label: item.label,
        fromLink: true,
      });
    }
  }
  for (const id of replaced) if (!placed.has(id)) choices.delete(id);
}

function referenceWitnesses(id: string, clause: GraphRequirement, target: string) {
  if (!referencedRecord(clause)) return [];
  return inputs(clause).map((input) => {
    const source = referencedRecord({ ...clause, ...input })!;
    return JSON.stringify([id, connectorKey(source, target, true)]);
  });
}

// A dependent's own prerequisites page names the authored condition. The
// reverse read that drew it may have proved that condition for a specific
// path. Follow the drawn occurrence and keep the page's full qualifications.
export function placedPrerequisite(
  graph: GraphModel,
  choice: GraphChoice,
): GraphChoice {
  if (choice.kind !== "prerequisite") return choice;
  const owner = graphItemId(choice.item)!;
  const { clauses } = independentClauses(graph.requirements.get(owner) ?? []);
  const drawn: GraphRequirement | undefined = clauses.find(
    (entry) => entry.path === choice.clause.path,
  );
  if (!drawn?.boundSubject) return choice;
  const clause = { ...choice.clause, boundSubject: drawn.boundSubject };
  return { ...choice, clause, id: occurrenceWitness(owner, clause) };
}

export function choiceConnectors(graph: GraphContents) {
  const connectors = new Map<string, string>();
  for (const edge of graph.relations.values()) {
    if (edge.contributions) {
      if (edge.leg === "result")
        for (const draw of edge.contributions) connectors.set(draw.id, edge.id);
      continue;
    }
    for (const { id, clause } of edge.witnesses ?? []) {
      connectors.set(id, edge.id);
      // Two dependents can share the same condition card. A reference
      // drawn for one is evidence only for its own authored witness.
      for (const key of referenceWitnesses(id, clause, edge.source))
        connectors.set(key, edge.id);
    }
    if (edge.reference) connectors.set(edge.id, edge.id);
    for (const route of edge.access ?? []) {
      const proof = route.path?.evidence;
      if (proof?.kind === "member")
        connectors.set(
          JSON.stringify([
            "membership",
            proof.step.offer,
            edge.target,
            route.path?.witness,
          ]),
          edge.id,
        );
      connectors.set(
        route.path?.id ?? JSON.stringify([edge.source, edge.target, route.id]),
        edge.id,
      );
    }
  }
  return connectors;
}

export function choiceConnector(
  connectors: ReadonlyMap<string, string>,
  choice: GraphChoice,
) {
  if (choice.kind === "dependent" && choice.reference)
    return connectors.has(choice.reference)
      ? connectors.get(JSON.stringify([choice.id, choice.reference]))
      : undefined;
  return (
    connectors.get(choice.id) ??
    (choice.kind === "access" && choice.route.path?.evidence?.kind === "member"
      ? connectors.get(
          JSON.stringify([
            "membership",
            choice.route.path.evidence.step.offer,
            choice.target,
            choice.route.path.witness,
          ]),
        )
      : undefined) ??
    (choice.kind === "access" && choice.route.kind === "reference"
      ? connectors.get(connectorKey(choice.source, choice.target, true))
      : undefined)
  );
}

export function addGraphChoices(
  graph: GraphModel,
  item: GraphItem,
  choices: Iterable<GraphChoice>,
  revealWitnesses = true,
): GraphModel | undefined {
  const nodes = new Map(graph.nodes);
  function addNode(id: string, node: GraphItem) {
    const existingNode = nodes.get(id);
    nodes.set(
      id,
      existingNode
        ? {
            ...node,
            ...existingNode,
            navigation: existingNode.navigation ?? node.navigation,
            optionCount: existingNode.optionCount ?? node.optionCount,
          }
        : node,
    );
  }
  const startingId = graphItemId(item);
  if (startingId && !nodes.has(startingId)) nodes.set(startingId, item);
  const requirements = new Map(graph.requirements);
  const access = new Map(graph.access);
  const drawnWitnesses = new Set(graph.drawnWitnesses);
  let changed = false;
  const comparisonRoots = new Set(graph.comparisonRoots);
  const hidden = new Map(graph.hidden);
  const excluded = new Map(graph.excluded);
  const supports = new Map(graph.supports);
  for (const choice of Array.from(choices).flatMap((c) => c.variants ?? [c])) {
    const id = graphItemId(choice.item)!;
    addNode(id, choice.item);
    if (excluded.delete(choice.id)) changed = true;
    if (choice.kind !== "access") {
      if (choice.kind === "dependent" && startingId) {
        const sources = new Set([...(supports.get(id) ?? []), startingId]);
        for (const leaf of walkProgressionRequirements([choice.clause])) {
          const peer = requirementItemId(id, leaf);
          if (graph.nodes.has(peer) && !graph.hidden?.has(occurrenceWitness(id, leaf)))
            sources.add(peer);
        }
        if (sources.size !== (supports.get(id)?.size ?? 0)) changed = true;
        supports.set(id, sources);
      }
      for (const entry of walkProgressionRequirements([choice.clause])) {
        const key = occurrenceWitness(id, entry);
        if (hidden.get(key)?.source === startingId || choice.kind === "prerequisite") {
          if (hidden.delete(key)) changed = true;
        }
      }
      const { group, clauses } = independentClauses(requirements.get(id) ?? []);
      const existing = clauses.find(({ path }) => path === choice.clause.path);
      const added = existing
        ? choice.kind === "dependent" && mergeInputs(existing, choice.clause)
        : choice.clause;
      if (added) {
        const entries = new Map(clauses.map((entry) => [entry.path, entry]));
        entries.set(added.path, added);
        const wrapper = choice.group ?? group;
        requirements.set(
          id,
          wrapper && entries.size > 1
            ? [
                {
                  ...wrapper,
                  body: {
                    kind: "all_of",
                    children: requirementChildren(wrapper).flatMap(
                      ({ path }) => entries.get(path) ?? [],
                    ),
                  },
                },
              ]
            : [...entries.values()],
        );
        changed = true;
      }
      if (revealWitnesses && !drawnWitnesses.has(choice.id)) {
        drawnWitnesses.add(choice.id);
        changed = true;
      }
      continue;
    }
    const {
      source,
      target,
      optionRequirements,
      contribution,
      scheduleGroup,
      scheduleIndex,
    } = choice;
    const route = scheduleGroup
      ? { ...choice.route, scheduleGroup, scheduleIndex }
      : choice.route;
    if (choice.comparison && !nodes.has(target)) {
      addNode(target, choice.comparison);
      comparisonRoots.add(graph.anchor);
      comparisonRoots.add(target);
    }
    if (contribution) {
      if (access.has(choice.id)) continue;
      addNode(source, graphNodeItem(contribution.provider));
      addNode(graphNodeId(contribution.input), graphNodeItem(contribution.input));
      access.set(choice.id, {
        source,
        target,
        routes: [route],
        draw: { id: choice.id, source, target, contribution, route },
      });
      changed = true;
      continue;
    }
    const key = connectorKey(source, target, route.kind === "reference");
    const existing = access.get(key);
    const same = existing?.routes.find((r) => routeKey(existing, r) === choice.id);
    if (existing && same) {
      // The reverse provider can be drawn first, before the scheduled page.
      const enrich = !!scheduleGroup && !same.scheduleGroup;
      if (
        enrich ||
        (existing.optionRequirements === undefined && optionRequirements !== undefined)
      ) {
        access.set(key, {
          ...existing,
          optionRequirements: existing.optionRequirements ?? optionRequirements,
          routes: enrich
            ? existing.routes.map((r) => (r === same ? route : r))
            : existing.routes,
        });
        changed = true;
      }
      continue;
    }
    access.set(key, {
      source,
      target,
      optionRequirements: optionRequirements ?? existing?.optionRequirements,
      routes: [...(existing?.routes ?? []), route],
    });
    changed = true;
  }
  return changed
    ? {
        ...graph,
        nodes,
        requirements,
        access,
        drawnWitnesses,
        support: graph.support ?? graph.anchor,
        supports,
        hidden,
        excluded,
        comparisonRoots: comparisonRoots.size ? comparisonRoots : undefined,
      }
    : undefined;
}

export function expandGraphBranch(
  graph: GraphModel,
  item: GraphItem,
  pages: readonly GraphBranchPage[],
): GraphModel | undefined {
  return addGraphChoices(
    graph,
    item,
    pages.flatMap((page) => [...branchChoices(item, page)]),
    false,
  );
}

function losesVisibleRelationships(before: GraphContents, after: GraphContents) {
  if ([...before.items.keys()].some((id) => !after.items.has(id))) return true;
  const key = ({ id, access, witnesses, source }: GraphRelation) =>
    JSON.stringify([
      id,
      witnesses?.flatMap(({ id, clause }) => [
        id,
        ...referenceWitnesses(id, clause, source),
      ]),
      access?.map(({ id }) => id),
    ]);
  const remaining = new Set([...after.relations.values()].map(key));
  return [...before.relations.values()].some((edge) => !remaining.has(key(edge)));
}

function removalRoutes(graph: GraphModel, scope: readonly GraphChoice[]) {
  const routes = new Set<string>();
  const suppliers = new Map<string, string>();
  for (const choice of scope) {
    if (choice.kind !== "access") continue;
    for (const leg of choice.variants ?? [choice]) {
      if (leg.kind !== "access") continue;
      routes.add(leg.id);
      const proof = leg.route.path?.evidence;
      if (proof?.kind === "member") {
        const edge = graph.access.get(connectorKey(leg.source, leg.target));
        for (const { path } of edge?.routes ?? []) {
          if (
            path?.evidence?.kind === "member" &&
            path.answer === leg.route.path?.answer &&
            path.evidence.step.pool === proof.step.pool &&
            path.evidence.step.offer !== proof.step.offer
          )
            routes.add(path.id);
        }
      }
      const offer = proof?.step.offer;
      if (offer && choice.supplier?.through && leg.target !== choice.target)
        suppliers.set(JSON.stringify([leg.target, offer]), leg.id);
    }
  }
  if (suppliers.size) {
    for (const { source, routes: outgoing } of graph.access.values()) {
      for (const { path } of outgoing) {
        if (!path?.evidence || routes.has(path.id)) continue;
        const offer = path.evidence.predecessor ?? path.evidence.step.offer;
        const retained = suppliers.get(JSON.stringify([source, offer]));
        if (retained) routes.delete(retained);
      }
    }
  }
  return routes;
}

function describeRule(entry: GraphRequirement): string {
  const children = requirementChildren(entry);
  if (!children.length) return entry.label + (entry.link_suffix ?? "");
  return (
    (entry.body.kind === "any_of" ? "Any of" : "All of") +
    " (" +
    children.map(describeRule).join(", ") +
    ")"
  );
}

export type HiddenInput = {
  owner: string;
  source: string;
  label: string;
  rule: string;
};
export type GraphCut = {
  node?: string;
  nodes?: readonly string[];
  uses?: readonly string[];
};

export function relationUses(edge: GraphRelation) {
  return [
    ...new Set([
      ...(edge.witnesses?.map((w) => w.id) ?? []),
      ...(edge.contributions?.map((c) => c.id) ?? []),
      ...(edge.access?.map((r) => r.path?.drawnPathId ?? routeKey(edge, r)) ?? []),
    ]),
  ];
}

export function removableNode(graph: GraphModel, id: string, item?: GraphItem) {
  return !!item && id !== (graph.support ?? graph.anchor) && !isJoin(item);
}

export function restoreGraphInput(graph: GraphModel, id: string) {
  if (!graph.hidden?.has(id)) return;
  const hidden = new Map(graph.hidden);
  hidden.delete(id);
  return { ...graph, hidden };
}

function routeKey(edge: Pick<GraphAccess, "source" | "target">, route: GraphRoute) {
  return route.path?.id ?? JSON.stringify([edge.source, edge.target, route.id]);
}

// A comparison loses its independent start only with the last supplying offer.
function comparisonRootsAfter(
  graph: GraphModel,
  access: GraphModel["access"],
  origin?: string,
) {
  const roots = new Set(graph.comparisonRoots);
  for (const root of roots) {
    if (root === origin) continue;
    const supplied = (edges: GraphModel["access"]) =>
      [...edges.values()].some(
        (e) =>
          e.target === root && e.routes.some((r) => r.path?.evidence?.kind === "offer"),
      );
    if (supplied(graph.access) && !supplied(access)) roots.delete(root);
  }
  return roots;
}

function linkAccess(
  access: GraphModel["access"],
  link: (from: string, to: string) => void,
) {
  function connect(a: string, b: string) {
    link(a, b);
    link(b, a);
  }
  for (const { source, target, draw, routes } of access.values()) {
    connect(source, target);
    if (draw) connect(source, graphNodeId(draw.contribution.input));
    for (const route of routes) {
      const middle = route.path?.via && graphItemId(route.path.via);
      if (middle) connect(source, middle);
    }
  }
}

function reachableFrom(
  start: string,
  roots: Set<string>,
  links: Map<string, Set<string>>,
) {
  const reached = new Set([start, ...roots]);
  for (const id of reached) for (const peer of links.get(id) ?? []) reached.add(peer);
  return reached;
}

function retainDrawingState(
  next: GraphModel,
  previous: GraphModel,
  keep: Pick<ReadonlySet<string>, "has">,
  hidden = previous.hidden,
  excluded = previous.excluded,
) {
  next.hidden = new Map(
    [...(hidden ?? [])].filter(([, entry]) => next.requirements.has(entry.owner)),
  );
  next.excluded = new Map(
    [...(excluded ?? [])].filter(([, { source }]) => keep.has(source)),
  );
  next.supports = new Map(
    [...(previous.supports ?? [])].filter(([id]) => next.requirements.has(id)),
  );
  const remaining = choiceConnectors(graphContents(next));
  next.drawnWitnesses = new Set(
    [...(previous.drawnWitnesses ?? [])].filter((id) => remaining.has(id)),
  );
}

/** A cut starts with occurrences, before visual grouping or proof shortening.
 * Only independent routes can retain a result. A hidden input still belongs
 * to the authored expression and can be restored without changing its text. */
export function cutGraph(
  graph: GraphModel,
  { node, nodes: selected = [], uses: exact = [] }: GraphCut,
) {
  const root = graph.support ?? graph.anchor;
  const before = graphContents(graph);
  const removing = new Set(selected);
  if (node) removing.add(node);
  for (const id of removing)
    if (!removableNode(graph, id, before.items.get(id))) return;
  const witnesses = new Set(exact);
  const hidden = new Map(graph.hidden);
  const excluded = new Map(graph.excluded);
  const access = new Map<string, GraphAccess>();
  let changed = false;
  for (const [key, edge] of graph.access) {
    const { source, target, draw } = edge;
    const drop =
      removing.has(source) ||
      removing.has(target) ||
      (draw &&
        (removing.has(graphNodeId(draw.contribution.input)) ||
          (draw.contribution.picks && removing.has(junctionId(draw.contribution)))));
    const retained = edge.routes.filter((r) => {
      const id = draw?.id ?? routeKey(edge, r);
      if (
        !drop &&
        !witnesses.has(id) &&
        !(r.path?.via && removing.has(graphItemId(r.path.via)!))
      )
        return true;
      if (r.path) excluded.set(id, { source, target, path: r.path });
      changed = true;
      return false;
    });
    if (retained.length)
      access.set(
        key,
        retained.length === edge.routes.length ? edge : { ...edge, routes: retained },
      );
  }
  retractPaths(graph, access);
  const roots = comparisonRootsAfter(graph, access, root);
  for (const id of removing) if (roots.delete(id)) changed = true;
  const links = new Map<string, Set<string>>();
  function link(a: string, b: string) {
    if (removing.has(a) || removing.has(b)) return;
    const next = links.get(a) ?? new Set<string>();
    next.add(b);
    links.set(a, next);
  }
  linkAccess(access, link);
  for (const [owner, entries] of graph.requirements) {
    if (removing.has(owner)) {
      changed = true;
      continue;
    }
    for (const clause of independentClauses(entries).clauses) {
      // Selecting a join's outgoing leg cuts the descendants of that
      // expression only, including the synthetic independent-clause root.
      const suppressed = new Set<string>();
      function mark(term: GraphRequirement, parent: boolean) {
        const cut = parent || witnesses.has(occurrenceWitness(owner, term));
        if (cut) suppressed.add(term.path);
        for (const child of requirementChildren(term)) mark(child, cut);
      }
      if (witnesses.size)
        mark(clause, witnesses.has(witnessId(owner, independentPrerequisitePath)));
      for (const leaf of walkProgressionRequirements([clause])) {
        if (requirementChildren(leaf).length) continue;
        for (const binding of inputs(leaf)) {
          const entry = { ...leaf, ...binding };
          const source = requirementItemId(owner, entry);
          const witness = occurrenceWitness(owner, entry);
          const reference = referencedRecord(entry);
          if (
            removing.has(source) ||
            (reference && removing.has(reference)) ||
            witnesses.has(witness) ||
            suppressed.has(leaf.path)
          ) {
            if (!hidden.has(witness)) {
              hidden.set(witness, {
                owner,
                source,
                label: before.items.get(source)?.label ?? leaf.label,
                rule: describeRule(clause),
              });
              changed = true;
            }
          }
          if (hidden.has(witness)) continue;
          link(owner, source);
          // A dependent drawn from an input can retain its result. Merely
          // reconstructing a sibling in the expression creates no new origin.
          if (!graph.supports?.has(owner) || graph.supports.get(owner)?.has(source))
            link(source, owner);
          if (reference) {
            link(owner, reference);
            link(reference, owner);
          }
        }
      }
    }
  }
  if (!changed) return;
  const keep = reachableFrom(root, roots, links);
  for (const [key, e] of access)
    if (!keep.has(e.source) || !keep.has(e.target)) access.delete(key);
  const requirements = new Map([...graph.requirements].filter(([id]) => keep.has(id)));
  const retainedNode = retainedProjection(graph, before, access);
  const nodes = new Map<string, GraphItem>();
  for (const id of keep) {
    if (id === root || graph.nodes.has(id)) nodes.set(id, retainedNode(id));
  }
  const next: GraphModel = {
    ...graph,
    anchor: root,
    support: root,
    nodes,
    requirements,
    access,
    comparisonRoots: roots.size > 1 ? roots : undefined,
  };
  retainDrawingState(next, graph, keep, hidden, excluded);
  return next;
}

// A reference line can stand for several dependents that use the same
// condition. Only a shared input can be detached without removing the
// condition itself. Keep the cut scoped to that dependent's authored clause.
export function sharedReferenceChoices(
  graph: GraphModel,
  contents: GraphContents,
  edge: GraphRelation,
) {
  const choices: GraphChoice[] = [];
  if (!edge.reference || edge.access) return choices;
  for (const [owner, tree] of graph.requirements) {
    const item = contents.items.get(owner);
    if (!item) continue;
    const { group, clauses } = independentClauses(tree);
    for (const clause of clauses) {
      for (const leaf of walkProgressionRequirements([clause])) {
        if (inputs(leaf).length < 2 || requirementItemId(owner, leaf) !== edge.target)
          continue;
        if (
          !inputs(leaf).some(
            (binding) => referencedRecord({ ...leaf, ...binding }) === edge.source,
          )
        )
          continue;
        choices.push(prerequisiteChoice(item, clause, leaf, "dependent", group, true));
        break;
      }
    }
  }
  return choices;
}

export function collapseGraphBranch(
  graph: GraphModel,
  id: string,
  direction: GraphDirection,
  contents: GraphContents,
  canvas: GraphContents,
  scope?: readonly GraphChoice[],
) {
  const selected = contents.items.get(id);
  if (!selected || !(graphSubject(selected) || selected.decision)) return;
  const adjacency = new Map<string, Set<string>>();
  const link = (from: string, to: string) => {
    const neighbors = adjacency.get(from) ?? new Set<string>();
    neighbors.add(to);
    adjacency.set(from, neighbors);
  };
  const routeIds = scope && removalRoutes(graph, scope);
  const clauses =
    scope &&
    new Set(
      scope.flatMap((choice) =>
        choice.kind === "access"
          ? []
          : [witnessId(graphItemId(choice.item)!, choice.clause.path)],
      ),
    );
  let cutsDependent = false;
  const retainedRequirements = new Map(graph.requirements);
  const removePrerequisites =
    direction === "up" && graph.requirements.has(id) && (!clauses || clauses.size > 0);
  // Cut only the matching input for reachability. Restore complete authored
  // clauses for any dependent still reached by a different path.
  for (const [owner, requirements] of graph.requirements) {
    if (owner === id && removePrerequisites) continue;
    for (const clause of independentClauses(requirements).clauses) {
      const cut =
        direction === "down" &&
        owner !== id &&
        (!clauses || clauses.has(witnessId(owner, clause.path)));
      for (const node of walkProgressionRequirements([clause])) {
        const bindings = visibleInputs(graph, owner, node);
        if (!bindings.length) continue;
        const remaining = cut
          ? bindings.filter((value) => inputId(node, value) !== id)
          : bindings;
        if (remaining.length && remaining.length !== bindings.length) {
          let kept = retainedRequirements.get(owner)!;
          if (kept === requirements) {
            kept = structuredClone(requirements);
            retainedRequirements.set(owner, kept);
          }
          const leaf = [...walkProgressionRequirements(kept)].find(
            (entry) => entry.path === node.path,
          )!;
          // Preserve hidden bindings so Restore can reveal them again.
          retainInputs(
            leaf,
            inputs(node).filter(
              (value) =>
                inputId(node, value) !== id ||
                graph.hidden?.has(occurrenceWitness(owner, { ...node, ...value })),
            ),
          );
        }
        for (const input of bindings.flatMap((binding) => [
          requirementSubject({ ...node, ...binding }),
          referencedRecord({ ...node, ...binding }),
        ])) {
          if (!input || !contents.items.has(input)) continue;
          if (cut && input === id) {
            cutsDependent = true;
            continue;
          }
          link(owner, input);
          link(input, owner);
        }
      }
    }
  }
  const access = new Map<string, GraphAccess>();
  let cutsAccess = false;
  for (const [key, bundle] of graph.access) {
    const { source, target, routes } = bundle;
    const { draw } = bundle;
    if (draw) {
      const input = graphNodeId(draw.contribution.input);
      const cut =
        direction === "up"
          ? target === id
          : source === id || input === id || junctionId(draw.contribution) === id;
      if (cut && (!routeIds || routeIds.has(draw.id))) {
        cutsAccess = true;
        continue;
      }
    }
    const cut =
      !draw && (direction === "up" ? !!routeIds || target === id : source === id);
    const kept = !cut
      ? routes
      : routeIds
        ? routes.filter(
            (route) =>
              !routeIds.has(
                route.path?.id ?? JSON.stringify([source, target, route.id]),
              ),
          )
        : [];
    if (kept.length !== routes.length) cutsAccess = true;
    if (!kept.length) continue;
    access.set(key, kept === routes ? bundle : { ...bundle, routes: kept });
  }
  retractPaths(graph, access);
  linkAccess(access, link);
  if (!removePrerequisites && !cutsDependent && !cutsAccess) return;
  const original = graph.comparisonRoots?.values().next().value;
  const roots = comparisonRootsAfter(graph, access, original);
  const preferred = selected.decision ? graphNodeId(selected.decision.provider) : id;
  const anchor =
    original && graph.comparisonRoots?.has(preferred) && !roots.has(preferred)
      ? original
      : preferred;
  const reachable = reachableFrom(anchor, roots, adjacency);
  return pruneGraph(
    { ...graph, requirements: retainedRequirements },
    contents,
    canvas,
    anchor,
    [...reachable].filter((owner) => owner !== id || !removePrerequisites),
    new Map(
      [...access].filter(
        ([, { source, target }]) => reachable.has(source) && reachable.has(target),
      ),
    ),
    roots.size > 1 ? roots : undefined,
  );
}

export function hideOtherBranches(
  graph: GraphModel,
  selected: string,
  contents: GraphContents,
  canvas: GraphContents,
) {
  const item = contents.items.get(selected);
  if (item?.decision) {
    const anchor = graphNodeId(item.decision.provider);
    const access = new Map(
      [...graph.access].filter(
        ([, { draw }]) => draw && junctionId(draw.contribution) === selected,
      ),
    );
    return pruneGraph(graph, contents, canvas, anchor, [], access);
  }
  const anchor =
    item && graphSubject(item) ? selected : shownDependents(contents, selected)[0];
  if (!anchor) return;
  const retained =
    anchor === selected ? [anchor, ...shownDependents(canvas, anchor)] : [anchor];
  const access = new Map(
    [...graph.access].filter(
      ([, { source, target, draw }]) =>
        source === anchor ||
        target === anchor ||
        (draw && graphNodeId(draw.contribution.input) === anchor),
    ),
  );
  return pruneGraph(graph, contents, canvas, anchor, retained, access);
}

// Exact cuts and whole-branch pruning must agree on the last surviving
// visit when a pool or member becomes detached from its final supplier.
function retainedProjection(
  graph: GraphModel,
  contents: GraphContents,
  access: GraphModel["access"],
) {
  const supplied = new Set(
    [...access.values()]
      .filter((edge) => edge.routes.some((r) => r.path?.evidence))
      .map((edge) => edge.target),
  );
  return (id: string) => {
    const projected = contents.items.get(id);
    const original = graph.nodes.get(id) ?? projected!;
    // A general pool or record must revert to its own unbound address.
    // An offer or its scoped member retains the last surviving visit.
    const bound = original.step
      ? original.step.offer
      : original.target?.kind === "record" && original.target.visit_scope;
    if (
      !original.initial &&
      bound &&
      projected?.arrivals?.length &&
      !supplied.has(id)
    ) {
      const filters = projected.origins?.some(({ path }) => path.label);
      const visitLabel = filters
        ? projected.visitLabel
        : projected.arrivals.length === 1
          ? "Through " + projected.arrivals[0].label
          : undefined;
      return {
        ...projected,
        origins: undefined,
        visitLabel,
        visitSource: undefined,
        omitSourceOnCard: false,
      };
    }
    return original;
  };
}

function pruneGraph(
  graph: GraphModel,
  contents: GraphContents,
  canvas: GraphContents,
  anchor: string,
  retained: Iterable<string>,
  access: Map<string, GraphAccess>,
  comparisonRoots?: ReadonlySet<string>,
) {
  const requirements = new Map(
    [...retained].flatMap((owner) => {
      const entries = graph.requirements.get(owner);
      return entries ? [[owner, entries] as const] : [];
    }),
  );
  const next: GraphModel = { anchor, nodes: new Map(), requirements, access };
  const retainedNode = retainedProjection(graph, contents, access);
  const keepNode = (id: string) => next.nodes.set(id, retainedNode(id));
  keepNode(anchor);
  if (comparisonRoots) {
    next.comparisonRoots = comparisonRoots;
    for (const root of comparisonRoots) keepNode(root);
  }
  for (const [owner, entries] of requirements) {
    keepNode(owner);
    for (const node of walkProgressionRequirements(entries)) {
      for (const binding of visibleInputs(graph, owner, node)) {
        const entry = { ...node, ...binding };
        for (const input of [requirementSubject(entry), referencedRecord(entry)]) {
          if (input && contents.items.has(input)) keepNode(input);
        }
      }
    }
  }
  for (const { source, target, draw } of access.values()) {
    if (draw) keepNode(graphNodeId(draw.contribution.input));
    keepNode(source);
    keepNode(target);
  }
  next.support = next.nodes.has(graph.support ?? graph.anchor)
    ? (graph.support ?? graph.anchor)
    : anchor;
  retainDrawingState(next, graph, next.nodes);
  if (losesVisibleRelationships(canvas, canvasProgression(graphContents(next))))
    return next;
}

export function directRecord(clause: ProgressionRequirementView) {
  if (clause.body.kind === "record" && clause.navigation && !qualifiedRecord(clause))
    return requirementSubject(clause);
}

export function isJoin(item: { kind: string }) {
  return item.kind === "all_of" || item.kind === "any_of";
}

// Existing manually drawn record paths also come from ordinary probes, which
// carry record qualification and navigation without one-step branch evidence.
function connectionFact(edge: GraphRelation) {
  if (edge.witnesses?.length !== 1) return;
  const { clause } = edge.witnesses[0];
  const { body, navigation } = clause;
  if (body.kind !== "record") return sharedPrerequisite(clause);
  if (
    body.qualification === "plain" &&
    clause.link_suffix == null &&
    navigation?.record_key === body.record_key &&
    !clause.subject_key
  )
    return recordNavigationIdentity(body.record_key, navigation);
}

/** Simplify the canvas while retaining the source expression for the inspector. */
export function canvasProgression({ items, relations, drawnWitnesses }: GraphContents) {
  const incoming = new Map<string, GraphRelation[]>();
  const owners = new Map<string, string>();
  for (const edge of relations.values()) {
    if (edge.reference || edge.accessOnly) continue;
    const inputs = incoming.get(edge.target) ?? [];
    inputs.push(edge);
    incoming.set(edge.target, inputs);
    if (isJoin(items.get(edge.source)!)) owners.set(edge.source, edge.target);
  }

  function requires(
    node: string,
    prerequisite: string,
    excluded?: Set<string>,
    fact?: string,
  ) {
    const visited = new Set(excluded);
    const remaining = [node];
    while (remaining.length) {
      const next = remaining.pop()!;
      if (visited.has(next)) continue;
      if (next === prerequisite) return true;
      visited.add(next);
      for (const input of incoming.get(next) ?? []) {
        if (input.alternative || input.qualified) continue;
        if (fact && input.source === prerequisite && connectionFact(input) !== fact)
          continue;
        remaining.push(input.source);
      }
    }
    return false;
  }

  const redundant = new Set<string>();
  const indirect = new Map<string, string>();
  const collapsed = new Map<string, GraphRelation>();
  for (const [target, inputs] of incoming) {
    const kind = items.get(target)!.kind;
    if (inputs.length < 2 || (kind !== "all_of" && kind !== "record")) continue;
    // A proof must not depend on the feat whose prerequisites we are simplifying.
    const excluded = new Set([target]);
    let owner = target;
    for (
      let parent = owners.get(owner);
      parent && !excluded.has(parent);
      parent = owners.get(owner)
    ) {
      owner = parent;
      excluded.add(parent);
    }
    const retained = inputs.filter((input) => {
      const fact = connectionFact(input);
      if (
        input.access ||
        input.qualified ||
        !fact ||
        inputs.some((other) => other !== input && other.source === input.source)
      )
        return true;
      const via = inputs.find(
        ({ source, qualified, alternative }) =>
          source !== input.source &&
          !qualified &&
          !alternative &&
          requires(source, input.source, excluded, fact) &&
          !requires(input.source, source, excluded) &&
          // Cyclic dependents cannot act as each other's reason to drop a shared prerequisite.
          !requires(source, owner),
      );
      if (!via) return true;
      const label = items.get(via.source)?.label;
      if (label && !isJoin(items.get(via.source)!))
        indirect.set(input.witnesses![0].id, label);
      if (input.witnesses?.some(({ id }) => drawnWitnesses?.has(id))) return true;
      redundant.add(input.id);
      return false;
    });
    if (kind === "all_of" && retained.length === 1) collapsed.set(target, retained[0]);
  }
  if (!redundant.size) return { items, relations, indirect };

  const canvasItems = new Map([...items].filter(([id]) => !collapsed.has(id)));
  const canvasRelations = new Map<string, GraphRelation>();
  for (const edge of relations.values()) {
    if (redundant.has(edge.id) || collapsed.has(edge.target)) continue;
    let source = edge.source;
    const surviving = collapsed.get(source);
    while (collapsed.has(source)) source = collapsed.get(source)!.source;
    // Independent clauses have their own action IDs. The synthetic ALL
    // container has no reading destination or separately drawable action.
    if (
      surviving &&
      edge.witnesses?.some(({ clause }) => clause.path === independentPrerequisitePath)
    ) {
      canvasRelations.set(surviving.id, { ...surviving, source, target: edge.target });
    } else {
      const id = source === edge.source ? edge.id : JSON.stringify([edge.id, source]);
      canvasRelations.set(id, { ...edge, id, source });
    }
  }
  return { items: canvasItems, relations: canvasRelations, indirect };
}

/** Follow occurrence joins to each visible record that names the starting card. */
export function shownDependents(graph: GraphContents, id: string) {
  const records = new Set<string>();
  const visited = new Set([id]);
  const visit = (source: string) => {
    for (const relation of graph.relations.values()) {
      if (
        relation.accessOnly ||
        relation.source !== source ||
        visited.has(relation.target)
      )
        continue;
      visited.add(relation.target);
      const target = graph.items.get(relation.target)!;
      if (isJoin(target) || relation.reference) visit(relation.target);
      else if (target.kind === "record") records.add(relation.target);
    }
  };
  visit(id);
  return [...records];
}
