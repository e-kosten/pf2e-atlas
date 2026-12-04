import type {
  ProgressionEntryView,
  ProgressionPathAccessView,
  ProgressionRequirementView,
  ProgressionView,
  RecordNavigationView,
} from "../../generated/atlas";
import { walkProgressionRequirements } from "./progressionRequirements";

export type GraphItem = {
  label: string;
  linkLabel?: string;
  kind: ProgressionRequirementView["kind"];
  navigation?: RecordNavigationView;
  level?: number;
};

export type GraphRelation = {
  id: string;
  source: string;
  target: string;
  alternative: boolean;
  reference?: true;
  accessOnly?: true;
  access?: readonly ProgressionPathAccessView[];
  optionRequirements?: Requirements;
};

export type GraphContents = {
  items: Map<string, GraphItem>;
  relations: Map<string, GraphRelation>;
};

type Requirements = readonly ProgressionRequirementView[];
type GraphAccess = {
  source: string;
  target: string;
  connectorId: string;
  routes: readonly ProgressionPathAccessView[];
  optionRequirements: Requirements;
};
type GraphAddition = {
  item: GraphItem;
  requirements?: Requirements;
  access?: Omit<GraphAccess, "connectorId">;
};
export type GraphBranchPage = Extract<
  ProgressionView["result"],
  { kind: "prerequisites" | "required_by" | "paths" }
>;

export type GraphDirection = "up" | "down";
export const graphDirections = ["up", "down"] as const;

export type GraphModel = {
  anchor: string;
  records: Map<string, GraphItem>;
  requirements: Map<string, Requirements>;
  access: Map<string, GraphAccess>;
};

export function recordId(navigation: RecordNavigationView) {
  return `record:${navigation.record_key}`;
}

export function startGraph(
  navigation: RecordNavigationView,
  prerequisites: Requirements,
  label: string,
  level?: number,
): GraphModel {
  const id = recordId(navigation);
  return {
    anchor: id,
    records: new Map([[id, { kind: "record", label, navigation, level }]]),
    requirements: new Map(prerequisites.length ? [[id, prerequisites]] : []),
    access: new Map(),
  };
}

export function graphContents(graph: GraphModel): GraphContents {
  const items = new Map([[graph.anchor, graph.records.get(graph.anchor)!]]);
  const relations = new Map<string, GraphRelation>();
  const references: { source: string; target: string }[] = [];
  for (const [owner, entries] of graph.requirements) {
    items.set(owner, graph.records.get(owner)!);
    for (const entry of entries) addRequirement(entry, owner, false);

    function addRequirement(
      entry: ProgressionRequirementView,
      target: string,
      alternative: boolean,
    ) {
      const id =
        entry.kind === "record" && entry.navigation
          ? recordId(entry.navigation)
          : JSON.stringify([owner, entry.path]);
      if (!items.has(id)) {
        items.set(
          id,
          graph.records.get(id) ?? {
            kind:
              entry.kind === "record" && !entry.navigation ? "unresolved" : entry.kind,
            label: entry.label + (entry.link_suffix ?? ""),
            linkLabel: entry.link_suffix ? entry.label : undefined,
            navigation: entry.navigation ?? undefined,
          },
        );
      }
      if (entry.kind !== "record" && entry.navigation) {
        const source = recordId(entry.navigation);
        if (source !== owner) references.push({ source, target: id });
      }
      if (id !== target) {
        const edge = requirementId(owner, entry.path, id, target);
        relations.set(edge, { id: edge, source: id, target, alternative });
      }
      for (const child of entry.children)
        addRequirement(child, id, entry.kind === "any_of");
    }
  }
  // When the referenced record is visible in its own right, link it to each
  // qualified occurrence without turning the record into proof of that condition.
  for (const { source, target } of references) {
    if (!items.has(source)) continue;
    const id = JSON.stringify([source, target]);
    relations.set(id, { id, source, target, alternative: false, reference: true });
  }
  const requirementsByPair = new Map(
    [...relations.values()]
      .filter(
        (edge) =>
          !edge.reference &&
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
      const record = graph.records.get(id);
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
    };
    relations.set(connectorId, {
      ...relation,
      id: connectorId,
      access: routes,
      optionRequirements: graph.requirements.get(target) ?? optionRequirements,
    });
  }
  return { items, relations };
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
      entry.navigation &&
      recordId(entry.navigation) === source
    )
      return requirementId(target, entry.path, source, target);
  }
}

export function accessLabel({ kind, level }: ProgressionPathAccessView) {
  const phrase =
    kind === "grant"
      ? "Grants"
      : kind === "required_dedication"
        ? "Requires dedication"
        : "Offers";
  return level != null ? `${phrase} at level ${level}` : phrase;
}

function entryItem(entry: ProgressionEntryView): GraphItem {
  return {
    kind: "record",
    label: entry.title,
    navigation: entry.navigation,
    level: entry.level ?? undefined,
  };
}

function witnessedDependent(
  owner: string,
  entry: ProgressionEntryView,
): GraphAddition | undefined {
  const paths = new Set(entry.witnesses.map(({ path }) => path));
  for (const { path, navigation } of walkProgressionRequirements(entry.requirements)) {
    if (paths.has(path) && navigation && recordId(navigation) === owner) {
      return {
        item: entryItem(entry),
        requirements: entry.requirements,
      };
    }
  }
}

export function* branchAdditions(
  graph: GraphModel,
  item: GraphItem,
  view: GraphBranchPage,
): Generator<GraphAddition> {
  if (item.kind !== "record" || !item.navigation) return;
  const id = recordId(item.navigation);
  if (view.kind === "prerequisites") {
    if (!graph.requirements.has(id) && view.prerequisites.length)
      yield { item, requirements: view.prerequisites };
    return;
  }
  if (view.kind === "paths") {
    const incoming = view.direction === "incoming";
    for (const { record, access } of view.page.entries) {
      const neighbor = recordId(record.navigation);
      if (neighbor === id) continue;
      const dependent =
        !incoming &&
        !graph.requirements.has(neighbor) &&
        witnessedDependent(id, record);
      const source = incoming ? neighbor : id;
      const target = incoming ? id : neighbor;
      const existing = graph.access.get(accessKey(source, target));
      const knownRoutes = new Set(existing?.routes.map((route) => route.id));
      const newAccess = access.filter((route) => !knownRoutes.has(route.id));
      if (dependent || newAccess.length) {
        yield {
          item: entryItem(record),
          requirements: dependent ? dependent.requirements : undefined,
          access: newAccess.length
            ? {
                source,
                target,
                routes: [...(existing?.routes ?? []), ...newAccess],
                optionRequirements: incoming
                  ? (graph.requirements.get(id) ?? [])
                  : record.requirements,
              }
            : undefined,
        };
      }
    }
    return;
  }
  for (const entry of view.page.entries) {
    const target = recordId(entry.navigation);
    if (target === id || graph.requirements.has(target)) continue;
    const addition = witnessedDependent(id, entry);
    if (addition) yield addition;
  }
}

export function expandGraphBranch(
  graph: GraphModel,
  item: GraphItem,
  pages: readonly GraphBranchPage[],
): GraphModel | undefined {
  const records = new Map(graph.records);
  const requirements = new Map(graph.requirements);
  const access = new Map(graph.access);
  let changed = false;
  for (const page of pages) {
    for (const addition of branchAdditions(
      { ...graph, requirements, access },
      item,
      page,
    )) {
      const id = recordId(addition.item.navigation!);
      records.set(id, addition.item);
      if (addition.requirements) requirements.set(id, addition.requirements);
      if (addition.access) {
        const { source, target } = addition.access;
        const key = accessKey(source, target);
        // Later pages may supply another role for a connector already drawn.
        const connectorId =
          access.get(key)?.connectorId ??
          directRequirementId(requirements.get(target), source, target) ??
          key;
        access.set(key, { ...addition.access, connectorId });
      }
      changed = true;
    }
  }
  return changed ? { ...graph, records, requirements, access } : undefined;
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
  if (contents.items.get(id)?.kind !== "record") return;
  const adjacency = new Map<string, Set<string>>();
  const link = (from: string, to: string) => {
    const neighbors = adjacency.get(from) ?? new Set<string>();
    neighbors.add(to);
    adjacency.set(from, neighbors);
  };
  let cutsDependent = false;
  for (const [owner, requirements] of graph.requirements) {
    if (owner === id && direction === "up") continue;
    for (const { navigation } of walkProgressionRequirements(requirements)) {
      if (!navigation) continue;
      const input = recordId(navigation);
      if (!contents.items.has(input)) continue;
      if (input === id && owner !== id && direction === "down") {
        cutsDependent = true;
        continue;
      }
      link(owner, input);
      link(input, owner);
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
  const anchor =
    contents.items.get(selected)?.kind === "record"
      ? selected
      : shownDependents(contents, selected)[0];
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
  const next: GraphModel = { anchor, records: new Map(), requirements, access };
  const keepRecord = (id: string) => next.records.set(id, contents.items.get(id)!);
  keepRecord(anchor);
  for (const [owner, entries] of requirements) {
    keepRecord(owner);
    for (const { navigation } of walkProgressionRequirements(entries)) {
      if (navigation && contents.items.has(recordId(navigation)))
        keepRecord(recordId(navigation));
    }
  }
  for (const { source, target } of access.values()) {
    keepRecord(source);
    keepRecord(target);
  }
  if (losesVisibleRelationships(canvas, canvasProgression(graphContents(next))))
    return next;
}

export function isJoin(item: GraphItem) {
  return item.kind === "all_of" || item.kind === "any_of";
}

/** Simplify the canvas while retaining the source expression for the inspector. */
export function canvasProgression({ items, relations }: GraphContents) {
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
      if (input.access || items.get(input.source)!.kind !== "record") return true;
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
