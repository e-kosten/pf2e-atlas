import type {
  ProgressionEntryView,
  ProgressionGraphSubject,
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
  subjectKey?: string;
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
  { kind: "prerequisites" | "required_by" | "paths" | "graph" }
>;

export type GraphDirection = "up" | "down";
export const graphDirections = ["up", "down"] as const;

export type GraphModel = {
  anchor: string;
  nodes: Map<string, GraphItem>;
  requirements: Map<string, Requirements>;
  access: Map<string, GraphAccess>;
};

export function recordId(navigation: RecordNavigationView) {
  return `record:${navigation.record_key}`;
}

export function graphSubject(item: GraphItem): ProgressionGraphSubject | undefined {
  if (item.kind === "record" && item.navigation)
    return { kind: "record", record_key: item.navigation.record_key };
  if (item.subjectKey) return { kind: "requirement", key: item.subjectKey };
}

function subjectId(subject: ProgressionGraphSubject) {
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
  const id = recordId(navigation);
  return {
    anchor: id,
    nodes: new Map([[id, { kind: "record", label, navigation, level }]]),
    requirements: new Map(prerequisites.length ? [[id, prerequisites]] : []),
    access: new Map(),
  };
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
      const id = requirementSubject(entry) ?? JSON.stringify([owner, entry.path]);
      if (!items.has(id)) {
        items.set(
          id,
          graph.nodes.get(id) ?? {
            kind:
              entry.kind === "record" && !entry.navigation ? "unresolved" : entry.kind,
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
        relations.set(edge, { id: edge, source: id, target, alternative });
      }
      for (const child of entry.children)
        addRequirement(child, id, entry.kind === "any_of");
    }
  }
  const requirementsByPair = new Map(
    [...relations.values()]
      .filter(
        (edge) =>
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
      optionRequirements: graph.requirements.get(target) ?? optionRequirements,
    });
  }
  // When the referenced record is visible in its own right, link it to each
  // qualified occurrence without turning the record into proof of that condition.
  for (const { source, target } of references) {
    if (!items.has(source) || graph.access.has(accessKey(source, target))) continue;
    const id = JSON.stringify([source, target]);
    relations.set(id, { id, source, target, alternative: false, reference: true });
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
  for (const requirement of walkProgressionRequirements(entry.requirements)) {
    if (!paths.has(requirement.path)) continue;
    const source = requirementSubject(requirement);
    const qualifiedRecord =
      requirement.kind !== "record" && requirement.navigation
        ? recordId(requirement.navigation)
        : undefined;
    if (source === owner || qualifiedRecord === owner) {
      return { item: entryItem(entry), requirements: entry.requirements };
    }
  }
}

export function* branchAdditions(
  graph: GraphModel,
  item: GraphItem,
  view: GraphBranchPage,
): Generator<GraphAddition> {
  const id = graphItemId(item);
  if (!id) return;
  if (view.kind === "graph") {
    const incoming = view.direction === "incoming";
    for (const { neighbor, route } of view.page.links) {
      const other = subjectId(neighbor.subject);
      if (other === id) continue;
      const source = incoming ? other : id;
      const target = incoming ? id : other;
      const existing = graph.access.get(accessKey(source, target));
      if (existing?.routes.some(({ id }) => id === route.id)) continue;
      yield {
        item: {
          kind: neighbor.kind,
          label: neighbor.label,
          level: neighbor.level ?? undefined,
          navigation: neighbor.navigation ?? undefined,
          subjectKey:
            neighbor.subject.kind === "requirement" ? neighbor.subject.key : undefined,
        },
        access: {
          source,
          target,
          routes: [route],
          optionRequirements: graph.requirements.get(target) ?? [],
        },
      };
    }
    for (const entry of view.page.dependents) {
      const target = recordId(entry.navigation);
      if (target === id || graph.requirements.has(target)) continue;
      const addition = witnessedDependent(id, entry);
      if (addition) yield addition;
    }
    return;
  }
  if (item.kind !== "record" || !item.navigation) return;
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
  const nodes = new Map(graph.nodes);
  const startingId = graphItemId(item);
  if (startingId) nodes.set(startingId, item);
  const requirements = new Map(graph.requirements);
  const access = new Map(graph.access);
  let changed = false;
  for (const page of pages) {
    for (const addition of branchAdditions(
      { ...graph, requirements, access },
      item,
      page,
    )) {
      const id = graphItemId(addition.item)!;
      nodes.set(id, addition.item);
      if (addition.requirements) requirements.set(id, addition.requirements);
      if (addition.access) {
        const { source, target } = addition.access;
        const key = accessKey(source, target);
        // Later pages may supply another role for a connector already drawn.
        const connectorId =
          access.get(key)?.connectorId ??
          directRequirementId(requirements.get(target), source, target) ??
          key;
        const routes = new Map(
          (access.get(key)?.routes ?? []).map((route) => [route.id, route]),
        );
        for (const route of addition.access.routes) routes.set(route.id, route);
        access.set(key, {
          ...addition.access,
          connectorId,
          routes: [...routes.values()],
        });
      }
      changed = true;
    }
  }
  return changed ? { ...graph, nodes, requirements, access } : undefined;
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
