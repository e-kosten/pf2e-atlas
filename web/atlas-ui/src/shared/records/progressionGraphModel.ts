import type {
  ProgressionEntryView,
  ProgressionPageView,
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

type Neighbors = {
  entries: ProgressionEntryView[];
  nextOffset?: number;
  shown: number;
};

export type GraphModel = {
  items: Map<string, GraphItem>;
  relations: Map<string, GraphRelation>;
  requirements: Set<string>;
  dependents: Map<string, Neighbors>;
};

const PAGE_REVEAL = 3;

export function recordId(navigation: RecordNavigationView) {
  return `record:${navigation.record_key}`;
}

export function copyGraph(graph: GraphModel): GraphModel {
  return {
    items: new Map(graph.items),
    relations: new Map(graph.relations),
    requirements: new Set(graph.requirements),
    dependents: new Map(graph.dependents),
  };
}

export function startGraph(view: ProgressionView, label: string, level?: number) {
  const graph: GraphModel = {
    items: new Map(),
    relations: new Map(),
    requirements: new Set(),
    dependents: new Map(),
  };
  const id = addRecord(graph, view.selection, label, level);
  addRequirements(graph, id, view.prerequisites);
  seedDependents(graph, id, view.required_by);
  revealDependents(graph, id);
  return graph;
}

function addRecord(
  graph: GraphModel,
  navigation: RecordNavigationView,
  label: string,
  level?: number,
  hasTitle = true,
) {
  const id = recordId(navigation);
  const previous = graph.items.get(id);
  if (!previous || (hasTitle && (previous.level == null || level != null))) {
    graph.items.set(id, {
      kind: "record",
      label,
      navigation,
      level: level ?? previous?.level,
    });
  }
  return id;
}

export function addRequirements(
  graph: GraphModel,
  owner: string,
  entries: ProgressionRequirementView[],
) {
  if (graph.requirements.has(owner)) return;
  graph.requirements.add(owner);
  const parents: { id: string; any: boolean }[] = [];
  for (const entry of entries) {
    parents.length = Math.min(parents.length, entry.depth);
    const parent = parents[parents.length - 1];
    const id = entry.navigation
      ? addRecord(graph, entry.navigation, entry.label, undefined, false)
      : JSON.stringify([owner, entry.path]);
    if (!entry.navigation) {
      const kind = entry.kind === "record" ? "unresolved" : entry.kind;
      graph.items.set(id, { kind, label: entry.label });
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

export function seedDependents(
  graph: GraphModel,
  id: string,
  page: ProgressionPageView,
) {
  if (graph.dependents.has(id)) return;
  graph.dependents.set(id, {
    entries: page.entries,
    nextOffset: page.next_offset,
    shown: 0,
  });
}

export function appendDependentPage(
  graph: GraphModel,
  id: string,
  page: ProgressionPageView,
) {
  const previous = graph.dependents.get(id);
  if (!previous) return;
  graph.dependents.set(id, {
    entries: [...previous.entries, ...page.entries],
    nextOffset: page.next_offset,
    shown: previous.shown,
  });
}

export function canRevealDependents(neighbors: Neighbors | undefined) {
  return (
    !neighbors ||
    neighbors.shown < neighbors.entries.length ||
    neighbors.nextOffset != null
  );
}

export function revealDependents(graph: GraphModel, id: string) {
  const neighbors = graph.dependents.get(id);
  if (!neighbors) return;
  const shown = Math.min(neighbors.entries.length, neighbors.shown + PAGE_REVEAL);
  for (const entry of neighbors.entries.slice(neighbors.shown, shown)) {
    // Reverse results point at exact occurrence paths in the dependent's expression.
    // The graph never adds a shortcut edge in place of an alternative or group.
    const sourcePaths = new Set(entry.witnesses.map(({ path }) => path));
    const linked = entry.requirements.some(
      (requirement) =>
        sourcePaths.has(requirement.path) &&
        requirement.navigation &&
        recordId(requirement.navigation) === id,
    );
    if (!linked) continue;
    const target = addRecord(graph, entry.navigation, entry.title, entry.level);
    addRequirements(graph, target, entry.requirements);
  }
  graph.dependents.set(id, { ...neighbors, shown });
}

export function isJoin(item: GraphItem) {
  return item.kind === "all_of" || item.kind === "any_of";
}

/** Simplify the canvas while retaining the source expression for the inspector. */
export function canvasProgression({ items, relations }: GraphModel) {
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
export function shownDependents(graph: GraphModel, id: string) {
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
