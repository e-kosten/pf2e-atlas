import type {
  ProgressionEntryView,
  ProgressionGraphSubject,
  ProgressionGraphNodeView,
  ProgressionPathAccessView,
  ProgressionRequirementView,
  ProgressionView,
  RecordNavigationView,
} from "../../generated/atlas";
import { walkProgressionRequirements } from "./progressionRequirements";

export type GraphItem = {
  label: string;
  linkLabel?: string;
  kind: ProgressionRequirementView["kind"] | "authored_text";
  navigation?: RecordNavigationView;
  level?: number;
  subjectKey?: string;
};

export type GraphRelation = {
  id: string;
  source: string;
  target: string;
  alternative: boolean;
  qualified?: true;
  witness?: string;
  reference?: true;
  accessOnly?: true;
  access?: readonly ProgressionPathAccessView[];
  optionRequirements?: Requirements;
};

export type GraphContents = {
  items: Map<string, GraphItem>;
  relations: Map<string, GraphRelation>;
  drawnWitnesses?: ReadonlySet<string>;
};

type Requirements = readonly ProgressionRequirementView[];
type GraphAccess = {
  source: string;
  target: string;
  connectorId: string;
  routes: readonly ProgressionPathAccessView[];
  optionRequirements: Requirements;
};
export type GraphChoice = {
  id: string;
  label: string;
  item: GraphItem;
} & (
  | {
      kind: "prerequisite" | "dependent";
      clause: ProgressionRequirementView;
      group?: ProgressionRequirementView;
      witness: string;
      requirementLabel: string;
      qualified?: boolean;
    }
  | {
      kind: "access";
      source: string;
      target: string;
      route: ProgressionPathAccessView;
      optionRequirements: Requirements;
    }
);
export type GraphBranchPage = Extract<
  ProgressionView["result"],
  { kind: "prerequisites" | "required_by" | "graph" }
>;

export type GraphDirection = "up" | "down";
export const graphDirections = ["up", "down"] as const;

export type GraphModel = {
  anchor: string;
  nodes: Map<string, GraphItem>;
  requirements: Map<string, Requirements>;
  access: Map<string, GraphAccess>;
  drawnWitnesses?: ReadonlySet<string>;
};

export function recordId(navigation: RecordNavigationView) {
  return `record:${navigation.record_key}`;
}

export function graphSubject(item: GraphItem): ProgressionGraphSubject | undefined {
  if (item.kind === "record" && item.navigation)
    return { kind: "record", record_key: item.navigation.record_key };
  if (item.subjectKey) return { kind: "requirement", key: item.subjectKey };
}

export function subjectId(subject: ProgressionGraphSubject) {
  return subject.kind === "record"
    ? "record:" + subject.record_key
    : "requirement:" + subject.key;
}

export function graphItemId(item: GraphItem): string | undefined {
  const subject = graphSubject(item);
  if (subject) return subjectId(subject);
}

function requirementSubject(entry: ProgressionRequirementView) {
  if (entry.kind === "record" && entry.navigation) return recordId(entry.navigation);
  if (entry.subject_key) return "requirement:" + entry.subject_key;
}

export function startGraph(
  navigation: RecordNavigationView,
  prerequisites: Requirements,
  label: string,
  level?: number,
): GraphModel {
  return startGraphForItem({ kind: "record", label, navigation, level }, prerequisites);
}

export function graphNodeItem(node: ProgressionGraphNodeView): GraphItem {
  return {
    kind: node.kind,
    label: node.label,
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
  if (entry.fact?.kind === "authored_text") return entry.fact.kind;
  if (entry.kind === "record" && !entry.navigation) return "unresolved";
  return entry.kind;
}

export function graphContents(graph: GraphModel): GraphContents {
  const items = new Map([[graph.anchor, graph.nodes.get(graph.anchor)!]]);
  const relations = new Map<string, GraphRelation>();
  const references: { source: string; target: string }[] = [];
  for (const [owner, entries] of graph.requirements) {
    items.set(owner, graph.nodes.get(owner)!);
    for (const entry of entries) addRequirement(entry, owner, false);

    function addRequirement(
      entry: ProgressionRequirementView,
      target: string,
      alternative: boolean,
    ) {
      const id = requirementItemId(owner, entry);
      if (!items.has(id)) {
        items.set(
          id,
          graph.nodes.get(id) ?? {
            kind: requirementCardKind(entry),
            label: entry.label + (entry.link_suffix ?? ""),
            linkLabel: entry.link_suffix ? entry.label : undefined,
            navigation: entry.navigation ?? undefined,
            subjectKey: entry.subject_key ?? undefined,
          },
        );
      }
      if (entry.kind !== "record" && entry.navigation) {
        const source = recordId(entry.navigation);
        if (source !== owner) references.push({ source, target: id });
      }
      if (id !== target) {
        const edge = requirementId(owner, entry.path, id, target);
        relations.set(edge, {
          id: edge,
          source: id,
          target,
          alternative,
          qualified: entry.link_suffix ? true : undefined,
          witness: witnessId(owner, entry.path),
        });
      }
      for (const child of entry.children)
        addRequirement(child, id, entry.kind === "any_of");
    }
  }
  const requirementsByPair = new Map(
    [...relations.values()]
      .filter(
        (edge) =>
          !edge.qualified &&
          items.get(edge.source)?.kind === "record" &&
          items.get(edge.target)?.kind === "record",
      )
      .map((edge) => [accessKey(edge.source, edge.target), edge.id]),
  );
  for (const [
    key,
    { source, target, connectorId, routes, optionRequirements },
  ] of graph.access) {
    for (const id of [source, target]) {
      const record = graph.nodes.get(id);
      if (record && !items.has(id)) items.set(id, record);
    }
    const matched = requirementsByPair.get(key);
    const requirement = matched ? relations.get(matched) : undefined;
    if (matched && matched !== connectorId) relations.delete(matched);
    const relation = requirement ?? {
      source,
      target,
      alternative: false,
      accessOnly: true as const,
      reference: routes.every(({ kind }) => kind === "reference")
        ? (true as const)
        : undefined,
    };
    relations.set(connectorId, {
      ...relation,
      id: connectorId,
      access: routes,
      optionRequirements: optionRequirements.length
        ? optionRequirements
        : (graph.requirements.get(target) ?? []),
    });
  }
  // When the referenced record is visible in its own right, link it to each
  // qualified occurrence without turning the record into proof of that condition.
  for (const { source, target } of references) {
    if (!items.has(source) || graph.access.has(accessKey(source, target))) continue;
    const id = JSON.stringify([source, target]);
    relations.set(id, { id, source, target, alternative: false, reference: true });
  }
  return { items, relations, drawnWitnesses: graph.drawnWitnesses };
}

function accessKey(source: string, target: string) {
  return JSON.stringify(["access", source, target]);
}

function requirementId(owner: string, path: string, source: string, target: string) {
  return JSON.stringify([owner, path, source, target]);
}

function directRequirementId(
  requirements: Requirements | undefined,
  source: string,
  target: string,
) {
  if (!requirements) return;
  for (let index = requirements.length - 1; index >= 0; index--) {
    const entry = requirements[index];
    if (
      entry.kind === "record" &&
      !entry.link_suffix &&
      entry.navigation &&
      recordId(entry.navigation) === source
    )
      return requirementId(target, entry.path, source, target);
  }
}

function entryItem(entry: ProgressionEntryView): GraphItem {
  return {
    kind: "record",
    label: entry.title,
    navigation: entry.navigation,
    level: entry.level ?? undefined,
  };
}

export function requirementItemId(owner: string, entry: ProgressionRequirementView) {
  return requirementSubject(entry) ?? JSON.stringify([owner, entry.path]);
}

export function witnessId(owner: string, path: string) {
  return JSON.stringify(["requirement", owner, path]);
}

export function graphRequirementWitness(graph: GraphModel, witness: string) {
  for (const [owner, requirements] of graph.requirements) {
    for (const entry of walkProgressionRequirements(requirements)) {
      if (witnessId(owner, entry.path) === witness) return entry;
    }
  }
}

// The service wraps independent authored clauses in this presentation-only group.
export const independentPrerequisitePath = "/requirements";
function independentClauses(requirements: Requirements) {
  const group =
    requirements.length === 1 &&
    requirements[0].kind === "all_of" &&
    requirements[0].path === independentPrerequisitePath
      ? requirements[0]
      : undefined;
  return { group, clauses: group?.children ?? requirements };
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
  const witness = witnessId(owner, entry.path);
  return {
    id: witness,
    kind,
    label:
      kind === "prerequisite" ? clause.label + (clause.link_suffix ?? "") : item.label,
    item,
    clause,
    group,
    witness,
    requirementLabel: entry.label + (entry.link_suffix ?? ""),
    qualified,
  };
}

function* dependentChoices(source: string, entry: ProgressionEntryView) {
  const item = entryItem(entry);
  const owner = graphItemId(item)!;
  if (owner === source) return;
  const paths = new Set(entry.witnesses.map(({ path }) => path));
  const { group, clauses } = independentClauses(entry.requirements);
  function* visit(
    node: ProgressionRequirementView,
    clause: ProgressionRequirementView,
  ): Generator<GraphChoice> {
    if (
      paths.has(node.path) &&
      (requirementSubject(node) === source ||
        (node.kind !== "record" &&
          node.navigation &&
          recordId(node.navigation) === source))
    ) {
      yield prerequisiteChoice(
        item,
        clause,
        node,
        "dependent",
        group,
        requirementSubject(node) !== source ||
          (node.kind === "record" && !!node.link_suffix),
      );
    }
    for (const child of node.children) yield* visit(child, clause);
  }
  for (const clause of clauses) yield* visit(clause, clause);
}

export function* branchChoices(
  item: GraphItem,
  view: GraphBranchPage,
): Generator<GraphChoice> {
  const id = graphItemId(item);
  if (!id) return;
  const access = (
    neighbor: GraphItem,
    route: ProgressionPathAccessView,
    incoming: boolean,
    optionRequirements: Requirements = [],
  ): GraphChoice => {
    const other = graphItemId(neighbor)!;
    const [source, target] = incoming ? [other, id] : [id, other];
    return {
      id: JSON.stringify([source, target, route.id]),
      kind: "access",
      item: neighbor,
      label: neighbor.label,
      source,
      target,
      route,
      optionRequirements,
    };
  };
  function* routes(
    entries: NonNullable<
      Extract<GraphBranchPage, { kind: "graph" }>["page"]["record_routes"]
    >,
    incoming: boolean,
  ) {
    for (const { record, access: values } of entries) {
      if (recordId(record.navigation) === id) continue;
      if (!incoming) yield* dependentChoices(id!, record);
      for (const route of values)
        yield access(
          entryItem(record),
          route,
          incoming,
          incoming ? [] : record.requirements,
        );
    }
  }
  switch (view.kind) {
    case "graph":
      for (const { neighbor, route } of view.page.links) {
        if (subjectId(neighbor.subject) === id) continue;
        yield access(graphNodeItem(neighbor), route, view.direction === "incoming");
      }
      for (const record of view.page.dependents) yield* dependentChoices(id, record);
      yield* routes(view.page.record_routes ?? [], view.direction === "incoming");
      break;
    case "required_by":
      for (const record of view.page.entries) yield* dependentChoices(id, record);
      break;
    case "prerequisites": {
      const { group, clauses } = independentClauses(view.prerequisites);
      for (const entry of clauses)
        yield prerequisiteChoice(item, entry, entry, "prerequisite", group);
      break;
    }
  }
}

export function choiceConnectors(graph: GraphContents) {
  const connectors = new Map<string, string>();
  for (const edge of graph.relations.values()) {
    if (edge.witness) connectors.set(edge.witness, edge.id);
    if (edge.reference)
      connectors.set(JSON.stringify([edge.source, edge.target, "reference"]), edge.id);
    for (const route of edge.access ?? [])
      connectors.set(JSON.stringify([edge.source, edge.target, route.id]), edge.id);
  }
  return connectors;
}

export function choiceConnector(
  connectors: ReadonlyMap<string, string>,
  choice: GraphChoice,
) {
  return (
    connectors.get(choice.id) ??
    (choice.kind === "access" && choice.route.kind === "reference"
      ? connectors.get(JSON.stringify([choice.source, choice.target, "reference"]))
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
  const startingId = graphItemId(item);
  if (startingId) nodes.set(startingId, item);
  const requirements = new Map(graph.requirements);
  const access = new Map(graph.access);
  const drawnWitnesses = new Set(graph.drawnWitnesses);
  let changed = false;
  for (const choice of choices) {
    const id = graphItemId(choice.item)!;
    nodes.set(id, choice.item);
    if (choice.kind !== "access") {
      const { group, clauses } = independentClauses(requirements.get(id) ?? []);
      if (!clauses.some(({ path }) => path === choice.clause.path)) {
        const entries = [...clauses, choice.clause];
        const wrapper = choice.group ?? group;
        requirements.set(
          id,
          wrapper && entries.length > 1
            ? [
                {
                  ...wrapper,
                  children: wrapper.children.filter(({ path }) =>
                    entries.some((entry) => entry.path === path),
                  ),
                },
              ]
            : entries,
        );
        changed = true;
      }
      if (revealWitnesses && !drawnWitnesses.has(choice.witness)) {
        drawnWitnesses.add(choice.witness);
        changed = true;
      }
      continue;
    }
    const { source, target, route, optionRequirements } = choice;
    const key = accessKey(source, target);
    const existing = access.get(key);
    if (existing?.routes.some(({ id }) => id === route.id)) continue;
    const connectorId =
      existing?.connectorId ??
      directRequirementId(requirements.get(target), source, target) ??
      key;
    access.set(key, {
      source,
      target,
      optionRequirements: optionRequirements.length
        ? optionRequirements
        : (existing?.optionRequirements ?? []),
      connectorId,
      routes: [...(existing?.routes ?? []), route],
    });
    changed = true;
  }
  return changed
    ? { ...graph, nodes, requirements, access, drawnWitnesses }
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
  const key = ({ source, target, alternative, access }: GraphRelation) =>
    JSON.stringify([source, target, alternative, access?.map(({ id }) => id)]);
  const remaining = new Set([...after.relations.values()].map(key));
  return [...before.relations.values()].some((edge) => !remaining.has(key(edge)));
}

export function collapseGraphBranch(
  graph: GraphModel,
  id: string,
  direction: GraphDirection,
  contents: GraphContents,
  canvas: GraphContents,
) {
  const selected = contents.items.get(id);
  if (!selected || !graphSubject(selected)) return;
  const adjacency = new Map<string, Set<string>>();
  const link = (from: string, to: string) => {
    const neighbors = adjacency.get(from) ?? new Set<string>();
    neighbors.add(to);
    adjacency.set(from, neighbors);
  };
  let cutsDependent = false;
  for (const [owner, requirements] of graph.requirements) {
    if (owner === id && direction === "up") continue;
    for (const requirement of walkProgressionRequirements(requirements)) {
      const subject = requirementSubject(requirement);
      const reference =
        requirement.kind !== "record" && requirement.navigation
          ? recordId(requirement.navigation)
          : undefined;
      for (const input of [subject, reference]) {
        if (!input || !contents.items.has(input)) continue;
        if (input === id && owner !== id && direction === "down") {
          cutsDependent = true;
          continue;
        }
        link(owner, input);
        link(input, owner);
      }
    }
  }
  const access = new Map(
    [...graph.access].filter(([, { source, target }]) => {
      if (direction === "up" ? target === id : source === id) return false;
      link(source, target);
      link(target, source);
      return true;
    }),
  );
  const cutsAccess = access.size < graph.access.size;
  if (
    direction === "up"
      ? !graph.requirements.has(id) && !cutsAccess
      : !cutsDependent && !cutsAccess
  )
    return;
  const reachable = new Set([id]);
  for (const owner of reachable) {
    for (const neighbor of adjacency.get(owner) ?? []) reachable.add(neighbor);
  }
  const retained = [...reachable].filter((owner) => owner !== id || direction !== "up");
  // Restore whole expressions after reachability. Their contextual inputs cannot
  // reopen the branches that were disconnected by the cut.
  return pruneGraph(
    graph,
    contents,
    canvas,
    id,
    retained,
    new Map(
      [...access].filter(
        ([, { source, target }]) => reachable.has(source) && reachable.has(target),
      ),
    ),
  );
}

export function hideOtherBranches(
  graph: GraphModel,
  selected: string,
  contents: GraphContents,
  canvas: GraphContents,
) {
  const item = contents.items.get(selected);
  const anchor =
    item && graphSubject(item) ? selected : shownDependents(contents, selected)[0];
  if (!anchor) return;
  const retained =
    anchor === selected ? [anchor, ...shownDependents(canvas, anchor)] : [anchor];
  const access = new Map(
    [...graph.access].filter(
      ([, { source, target }]) => source === anchor || target === anchor,
    ),
  );
  return pruneGraph(graph, contents, canvas, anchor, retained, access);
}

function pruneGraph(
  graph: GraphModel,
  contents: GraphContents,
  canvas: GraphContents,
  anchor: string,
  retained: Iterable<string>,
  access: Map<string, GraphAccess>,
) {
  const requirements = new Map(
    [...retained].flatMap((owner) => {
      const entries = graph.requirements.get(owner);
      return entries ? [[owner, entries] as const] : [];
    }),
  );
  const next: GraphModel = { anchor, nodes: new Map(), requirements, access };
  const keepNode = (id: string) => next.nodes.set(id, contents.items.get(id)!);
  keepNode(anchor);
  for (const [owner, entries] of requirements) {
    keepNode(owner);
    for (const { navigation } of walkProgressionRequirements(entries)) {
      if (navigation && contents.items.has(recordId(navigation)))
        keepNode(recordId(navigation));
    }
  }
  for (const { source, target } of access.values()) {
    keepNode(source);
    keepNode(target);
  }
  const remaining = choiceConnectors(graphContents(next));
  next.drawnWitnesses = new Set(
    [...(graph.drawnWitnesses ?? [])].filter((id) => remaining.has(id)),
  );
  if (losesVisibleRelationships(canvas, canvasProgression(graphContents(next))))
    return next;
}

export function isDirectPrerequisite(edge: GraphRelation, contents: GraphContents) {
  return (
    !edge.accessOnly &&
    !edge.alternative &&
    !edge.qualified &&
    !edge.reference &&
    contents.items.get(edge.source)?.kind === "record" &&
    contents.items.get(edge.target)?.kind === "record" &&
    // A simplified join can look direct on the canvas. Use the logical endpoints.
    contents.relations.get(edge.id)?.source === edge.source
  );
}

export function directPrerequisitePeers(
  selected: string,
  direction: GraphDirection,
  contents: GraphContents,
  painted: Iterable<GraphRelation>,
  inspected: readonly { choice: GraphChoice; connector?: string }[],
) {
  const peers = new Set<string>();
  if (contents.items.get(selected)?.kind !== "record") return peers;
  for (const { choice, connector } of inspected) {
    if (choice.kind === "access") continue;
    const { clause } = choice;
    if (
      connector ||
      choice.group ||
      clause.kind !== "record" ||
      !clause.navigation ||
      clause.link_suffix
    )
      continue;
    const provider = recordId(clause.navigation);
    const peer = direction === "up" ? provider : graphItemId(choice.item);
    if (peer && (direction === "up" || provider === selected)) peers.add(peer);
  }
  for (const edge of painted) {
    const anchor = direction === "up" ? edge.target : edge.source;
    if (anchor === selected && isDirectPrerequisite(edge, contents))
      peers.add(direction === "up" ? edge.source : edge.target);
  }
  return peers;
}

export function isSupersededOffer(
  choice: GraphChoice,
  direction: GraphDirection,
  prerequisitePeers: ReadonlySet<string>,
) {
  return (
    choice.kind === "access" &&
    choice.route.kind === "offer" &&
    prerequisitePeers.has(direction === "up" ? choice.source : choice.target)
  );
}

export function isJoin(item: GraphItem) {
  return item.kind === "all_of" || item.kind === "any_of";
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

  function requires(node: string, prerequisite: string, excluded?: Set<string>) {
    const visited = new Set(excluded);
    const remaining = [node];
    while (remaining.length) {
      const next = remaining.pop()!;
      if (visited.has(next)) continue;
      if (next === prerequisite) return true;
      visited.add(next);
      for (const input of incoming.get(next) ?? []) {
        if (!input.alternative) remaining.push(input.source);
      }
    }
    return false;
  }

  const redundant = new Set<string>();
  const collapsed = new Map<string, string>();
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
      if (
        input.access ||
        (input.witness && drawnWitnesses?.has(input.witness)) ||
        items.get(input.source)!.kind !== "record"
      )
        return true;
      if (
        !inputs.some(
          ({ source }) =>
            source !== input.source &&
            requires(source, input.source, excluded) &&
            !requires(input.source, source, excluded) &&
            // Cyclic dependents cannot act as each other's reason to drop a shared prerequisite.
            !requires(source, owner),
        )
      )
        return true;
      redundant.add(input.id);
      return false;
    });
    if (kind === "all_of" && retained.length === 1)
      collapsed.set(target, retained[0].source);
  }
  if (!redundant.size) return { items, relations };

  const canvasItems = new Map([...items].filter(([id]) => !collapsed.has(id)));
  const canvasRelations = new Map<string, GraphRelation>();
  for (const edge of relations.values()) {
    if (redundant.has(edge.id) || collapsed.has(edge.target)) continue;
    let source = edge.source;
    while (collapsed.has(source)) source = collapsed.get(source)!;
    const id = source === edge.source ? edge.id : JSON.stringify([edge.id, source]);
    canvasRelations.set(id, { ...edge, id, source });
  }
  return { items: canvasItems, relations: canvasRelations };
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
