import type {
  ProgressionEntryView,
  ProgressionRequirementView,
  ProgressionView,
  RecordNavigationView,
} from "../../generated/atlas";

export type GraphItem = {
  label: string;
  kind:
    "record" | "all_of" | "any_of" | "proficiency" | "attribute_minimum" | "unresolved";
  navigation?: RecordNavigationView;
  level?: number;
};

export type GraphRelation = {
  id: string;
  source: string;
  target: string;
  alternative: boolean;
};

type GraphContents = {
  items: Map<string, GraphItem>;
  relations: Map<string, GraphRelation>;
};

type Requirements = readonly ProgressionRequirementView[];
type Dependent = { item: GraphItem; requirements: Requirements };
type PagePosition = { offset?: number; index: number };
type OpenDependents = {
  records: Map<string, Dependent>;
  position: PagePosition | null;
};

export type GraphDirection = "up" | "down";
export type GraphModel = GraphContents & {
  anchor: string;
  requirements: Map<string, Requirements>;
  prerequisites: Map<string, Requirements>;
  dependents: Map<string, OpenDependents>;
};

const firstPage: PagePosition = { index: 0 };
const pageReveal = 3;

export function recordId(navigation: RecordNavigationView) {
  return `record:${navigation.record_key}`;
}

function emptyGraph(id: string, item: GraphItem): GraphModel {
  return {
    anchor: id,
    items: new Map([[id, item]]),
    relations: new Map(),
    requirements: new Map(),
    prerequisites: new Map(),
    dependents: new Map(),
  };
}

function copyGraph(graph: GraphModel): GraphModel {
  return {
    anchor: graph.anchor,
    items: new Map(graph.items),
    relations: new Map(graph.relations),
    requirements: new Map(graph.requirements),
    prerequisites: new Map(graph.prerequisites),
    dependents: new Map(graph.dependents),
  };
}

export function startGraph(view: ProgressionView, label: string, level?: number) {
  const id = recordId(view.selection);
  const source = emptyGraph(id, {
    kind: "record",
    label,
    navigation: view.selection,
    level,
  });
  openPrerequisites(source, id, view.prerequisites);
  const result = scanGraphBranch(source, id, "down", (offset) =>
    offset == null ? view : undefined,
  );
  return "graph" in result && result.added ? result.graph : source;
}

function openPrerequisites(graph: GraphModel, owner: string, entries: Requirements) {
  if (entries.length) graph.prerequisites.set(owner, entries);
  addRequirements(graph, owner, entries);
}

export function addRequirements(
  graph: GraphModel,
  owner: string,
  entries: Requirements,
) {
  if (graph.requirements.has(owner)) return;
  graph.requirements.set(owner, entries);
  const parents: { id: string; any: boolean }[] = [];
  for (const entry of entries) {
    parents.length = Math.min(parents.length, entry.depth);
    const parent = parents[parents.length - 1];
    const id = entry.navigation
      ? recordId(entry.navigation)
      : JSON.stringify([owner, entry.path]);
    if (!graph.items.has(id)) {
      const kind =
        entry.kind === "record" && !entry.navigation ? "unresolved" : entry.kind;
      graph.items.set(id, {
        kind,
        label: entry.label,
        navigation: entry.navigation ?? undefined,
      });
    }
    const alternative = parent?.any ?? false;
    const target = parent?.id ?? owner;
    if (id !== target) {
      const edge = JSON.stringify([owner, entry.path, id, target]);
      graph.relations.set(edge, { id: edge, source: id, target, alternative });
    }
    parents.push({ id, any: entry.kind === "any_of" });
  }
}

function witnessedDependent(
  owner: string,
  entry: ProgressionEntryView,
): Dependent | undefined {
  const paths = new Set(entry.witnesses.map(({ path }) => path));
  if (
    !entry.requirements.some(
      ({ path, navigation }) =>
        paths.has(path) && navigation && recordId(navigation) === owner,
    )
  )
    return;
  return {
    item: {
      kind: "record",
      label: entry.title,
      navigation: entry.navigation,
      level: entry.level,
    },
    requirements: entry.requirements,
  };
}

function addDependent(graph: GraphModel, id: string, dependent: Dependent) {
  const previous = graph.items.get(id);
  if (previous?.level == null || dependent.item.level != null)
    graph.items.set(id, dependent.item);
  addRequirements(graph, id, dependent.requirements);
}

export function addsVisibleRelationships(before: GraphContents, after: GraphContents) {
  if ([...after.items.keys()].some((id) => !before.items.has(id))) return true;
  const key = ({ source, target, alternative }: GraphRelation) =>
    JSON.stringify([source, target, alternative]);
  const oldEdges = new Set([...before.relations.values()].map(key));
  return [...after.relations.values()].some((edge) => !oldEdges.has(key(edge)));
}

export function scanGraphBranch(
  source: GraphModel,
  id: string,
  direction: GraphDirection,
  lookup: (offset?: number) => ProgressionView | undefined,
  limit = pageReveal,
): { graph: GraphModel; added: number } | { offset?: number } {
  if (direction === "up") {
    if (source.requirements.has(id)) return { graph: source, added: 0 };
    const overview = lookup();
    if (!overview) return {};
    const graph = copyGraph(source);
    openPrerequisites(graph, id, overview.prerequisites);
    return {
      graph,
      added: Number(
        addsVisibleRelationships(canvasProgression(source), canvasProgression(graph)),
      ),
    };
  }

  let graph = source;
  let added = 0;
  const disclosed = source.dependents.get(id);
  const records = new Map(disclosed?.records);
  let position = disclosed ? disclosed.position : firstPage;
  while (position && added < limit) {
    const { offset, index } = position;
    const page = lookup(offset)?.required_by;
    if (!page) {
      if (!added) return { offset };
      break;
    }
    const entry = page.entries[index];
    if (!entry) {
      const next = page.next_offset;
      position =
        next != null && next > (offset ?? 0) ? { offset: next, index: 0 } : null;
      continue;
    }
    position = { offset, index: index + 1 };
    const target = recordId(entry.navigation);
    if (target === id || records.has(target)) continue;
    const dependent = witnessedDependent(id, entry);
    if (!dependent) continue;
    const candidate = copyGraph(graph);
    addDependent(candidate, target, dependent);
    if (
      addsVisibleRelationships(canvasProgression(graph), canvasProgression(candidate))
    )
      added += 1;
    // A valid overlapping result belongs to this open branch, too.
    records.set(target, dependent);
    graph = candidate;
  }
  if (!added) return { graph: source, added: 0 };
  graph.dependents.set(id, { records, position });
  return { graph, added };
}

/** Withdraw one contribution, then replay only branches still attached to the graph. */
export function collapseGraphBranch(
  source: GraphModel,
  id: string,
  direction: GraphDirection,
) {
  if (!(direction === "up" ? source.prerequisites : source.dependents).has(id)) return;
  const next = emptyGraph(source.anchor, source.items.get(source.anchor)!);
  // Map iteration also visits newly discovered cards. An isolated cycle never enters the worklist.
  for (const [owner] of next.items) {
    const requirements = source.prerequisites.get(owner);
    if (requirements && (owner !== id || direction !== "up"))
      openPrerequisites(next, owner, requirements);
    const dependents = source.dependents.get(owner);
    if (dependents && (owner !== id || direction !== "down")) {
      next.dependents.set(owner, dependents);
      for (const [target, dependent] of dependents.records)
        addDependent(next, target, dependent);
    }
  }
  for (const [survivor, item] of next.items)
    next.items.set(survivor, source.items.get(survivor) ?? item);
  if (addsVisibleRelationships(canvasProgression(next), canvasProgression(source)))
    return next;
}

export function hideOtherBranches(source: GraphModel, selected: string) {
  const canvas = canvasProgression(source);
  const selectedItem = source.items.get(selected);
  const anchor = selectedItem?.navigation
    ? selected
    : shownDependents(source, selected)[0];
  if (!anchor) return;

  const next = emptyGraph(anchor, source.items.get(anchor)!);
  const requirements = source.requirements.get(anchor);
  if (requirements) openPrerequisites(next, anchor, requirements);
  if (anchor === selected) {
    const records = new Map<string, Dependent>();
    for (const id of shownDependents(canvas, anchor)) {
      const dependent = {
        item: source.items.get(id)!,
        requirements: source.requirements.get(id)!,
      };
      addDependent(next, id, dependent);
      records.set(id, dependent);
    }
    if (records.size) {
      const previous = source.dependents.get(anchor);
      const keepPosition =
        previous && [...previous.records.keys()].every((id) => records.has(id));
      next.dependents.set(anchor, {
        records,
        position: keepPosition ? previous.position : firstPage,
      });
    }
  }
  for (const [survivor, item] of next.items)
    next.items.set(survivor, source.items.get(survivor) ?? item);
  if (addsVisibleRelationships(canvasProgression(next), canvas)) return next;
}

export function isJoin(item: GraphItem) {
  return item.kind === "all_of" || item.kind === "any_of";
}

/** Simplify the canvas while retaining the source expression for the inspector. */
export function canvasProgression({ items, relations }: GraphContents) {
  const incoming = new Map<string, GraphRelation[]>();
  const owners = new Map<string, string>();
  for (const edge of relations.values()) {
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
      if (items.get(input.source)!.kind !== "record") return true;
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
      if (relation.source !== source || visited.has(relation.target)) continue;
      visited.add(relation.target);
      const target = graph.items.get(relation.target)!;
      if (isJoin(target)) visit(relation.target);
      else if (target.navigation) records.add(relation.target);
    }
  };
  visit(id);
  return [...records];
}
