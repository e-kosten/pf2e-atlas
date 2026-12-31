import {
  addGraphChoices,
  collapseGraphBranch,
  cutGraph,
  hideOtherBranches,
  restoreGraphInput,
  expandGraphBranch,
  type GraphBranchPage,
  choiceConnector,
  choiceConnectors,
  placedPrerequisite,
  relationUses,
  removableNode,
  isComparison,
  type GraphDirection,
  graphContents,
  canvasProgression,
  isJoin,
  type GraphItem,
  type GraphChoice,
  type GraphModel,
} from "./progressionGraphModel";
import type { ProgressionTarget } from "../../app/progressionLocation";
import { displayedGroupEdge, type DrawnGroup } from "./progressionGraphDisplay";
import { editableUses } from "./progressionGraphBranch";
import type { GraphFrame } from "./progressionGraphTransition";
import { inspectorRowNode, type InspectedChoice } from "./progressionGraphInspection";

export type GraphAddition = {
  direction: GraphDirection;
  row: InspectedChoice;
};

export type BranchEdit =
  | { kind: "collapse-up" | "hide"; id: string }
  | { kind: "collapse-down"; id: string; choices?: readonly GraphChoice[] };

export type RemovalEdit =
  | BranchEdit
  | { kind: "unpin"; id: string; key: string }
  | { kind: "remove-card"; id: string }
  | { kind: "remove-selection"; id: string; nodes: readonly string[] }
  | { kind: "remove-connection"; id: string; use: string }
  | GroupRemoval
  | { kind: "remove-reference"; id: string; choice: GraphChoice };

type GroupRemoval = {
  kind: "remove-group";
  id: string;
  groupId: string;
  role: DrawnGroup["role"];
  members: readonly string[];
  uses: readonly string[];
};

// A visual group is only a guard. Only original occurrences reach cutGraph.
export function groupRemoval(
  frame: GraphFrame,
  groupId: string,
): GroupRemoval | undefined {
  const group = displayedGroupEdge(frame.layout, groupId)?.group;
  if (!group || !frame.canvas.items.has(group.endpoint)) return;
  const uses = new Set<string>();
  const members = new Set<string>();
  for (const { id, relation } of group.members) {
    const [member, endpoint] =
      group.role === "providers"
        ? [relation.source, relation.target]
        : [relation.target, relation.source];
    // React Query can share a structurally equal row across layouts.
    // Check the current relation and its occurrences, never object identity.
    const live = frame.canvas.relations.get(relation.id);
    if (
      member !== id ||
      endpoint !== group.endpoint ||
      members.has(id) ||
      !live ||
      live.source !== relation.source ||
      live.target !== relation.target
    )
      return;
    members.add(id);
    const ids = relationUses(live);
    if (!ids.length || !sameSet(ids, relationUses(relation))) return;
    for (const use of ids) uses.add(use);
  }
  return {
    kind: "remove-group",
    id: group.endpoint,
    groupId,
    role: group.role,
    members: [...members],
    uses: [...uses],
  };
}

function sameSet(a: readonly string[], b: readonly string[]) {
  const values = new Set(b);
  return a.length === b.length && a.every((value) => values.has(value));
}

// Orientation and geometry changes keep the frame version, but can dissolve
// a small stack. Check the current drawing before preview, execution and retry.
export function matchesGroup(frame: GraphFrame, edit: GroupRemoval) {
  const current = groupRemoval(frame, edit.groupId);
  return (
    !!current &&
    current.id === edit.id &&
    current.role === edit.role &&
    sameSet(current.members, edit.members) &&
    sameSet(current.uses, edit.uses)
  );
}

export type GraphEdit =
  | RemovalEdit
  | {
      kind: "add" | "draw-line";
      id: string;
      direction: GraphDirection;
      choice: GraphChoice;
    }
  | {
      kind: "add-rows";
      id: string;
      owner: ProgressionTarget;
      additions: readonly GraphAddition[];
    }
  | { kind: "incoming"; id: string; page: GraphBranchPage }
  | { kind: "restore"; id: string; key: string };

export function expansionDirection(edit: GraphEdit) {
  switch (edit.kind) {
    case "restore":
    case "incoming":
      return "up";
    case "draw-line":
    case "add":
      return edit.direction;
    case "add-rows":
      return edit.additions.every((a) => a.direction === "up") ? "up" : "down";
  }
}

export function editKey(edit: GraphEdit) {
  const { kind, id } = edit;
  switch (edit.kind) {
    case "draw-line":
    case "add":
    case "remove-reference":
      return JSON.stringify([kind, id, edit.choice.id]);
    case "restore":
    case "unpin":
      return JSON.stringify([kind, id, edit.key]);
    case "remove-group":
      return JSON.stringify([kind, id, edit.uses]);
    case "remove-selection":
      return JSON.stringify([kind, id, edit.nodes]);
    case "remove-connection":
      return JSON.stringify([kind, id, edit.use]);
    case "add-rows":
      return JSON.stringify([
        kind,
        id,
        edit.owner,
        edit.additions.map((a) => [a.direction, a.row.choice.id]),
      ]);
    case "collapse-down":
      return JSON.stringify([kind, id, edit.choices?.map((c) => c.id)]);
    default:
      return JSON.stringify([kind, id]);
  }
}

// Layout-only changes keep the same logical frame version. All readers of
// a given immutable canvas can share the same occurrence lookup.
const indices = new WeakMap<
  GraphFrame["canvas"],
  ReturnType<typeof choiceConnectors>
>();
export function frameConnectors(frame: GraphFrame) {
  let index = indices.get(frame.canvas);
  if (!index) {
    index = choiceConnectors(frame.canvas);
    indices.set(frame.canvas, index);
  }
  return index;
}

export function removableCard(frame: GraphFrame, id: string) {
  return removableNode(frame.graph, id, frame.canvas.items.get(id));
}

function proposedAddition(
  frame: GraphFrame,
  item: GraphItem,
  choices: readonly GraphChoice[],
) {
  const painted = frameConnectors(frame);
  const missing = choices
    .map((c) => placedPrerequisite(frame.graph, c))
    .filter((c) => frame.graph.excluded?.has(c.id) || !choiceConnector(painted, c));
  return missing.length ? addGraphChoices(frame.graph, item, missing) : undefined;
}
// Resolve every requested use against the same drawing. In particular a
// newly supplied sibling must never become an independent origin by accident.
export function proposedBatch(
  frame: GraphFrame,
  item: GraphItem,
  additions: readonly GraphAddition[],
) {
  const painted = frameConnectors(frame);
  const uses = new Map<string, GraphChoice>();
  for (const { row } of additions) {
    if (row.connector || row.via || row.represented) return;
    const resolved = (row.occurrences ?? [row.choice])
      .flatMap((c) => c.variants ?? [c])
      .map((c) => placedPrerequisite(frame.graph, c))
      .filter(
        (c) =>
          !isComparison(c) &&
          (frame.graph.excluded?.has(c.id) || !choiceConnector(painted, c)),
      );
    if (!resolved.length) return;
    for (const c of resolved) uses.set(c.id, c);
  }
  return uses.size ? addGraphChoices(frame.graph, item, uses.values()) : undefined;
}

export function proposalInputs(frame: GraphFrame, id: string, item: GraphItem) {
  // Rows are immutable snapshots of the live catalog. Pagination and a
  // different visit replace the row even if its label stays the same.
  const subtitles = new WeakMap<GraphAddition, string | undefined>();
  return (additions: readonly GraphAddition[]) => {
    const single = additions.length === 1 ? additions[0] : undefined;
    if (single && subtitles.has(single)) return subtitles.get(single);
    // A simple offer only adds its destination. Contributions, variants,
    // intermediates and prerequisite clauses still need the full projection.
    if (
      frame.canvas.items.has(id) &&
      additions.every(({ row, direction }) =>
        (row.occurrences ?? [row.choice]).every(
          (c) =>
            c.kind === "access" &&
            !c.contribution &&
            !c.comparison &&
            !c.variants &&
            !c.route.path?.via &&
            (direction === "down" ? c.source : c.target) === id &&
            (direction === "down" ? c.target : c.source) ===
              inspectorRowNode(row, direction),
        ),
      )
    )
      return "";
    const graph = proposedBatch(frame, item, additions);
    const extra =
      graph &&
      extraInputs(
        frame,
        graph,
        new Set(
          additions.map(({ row, direction }) => inspectorRowNode(row, direction)),
        ),
      );
    if (single) subtitles.set(single, extra);
    return extra;
  };
}

export function proposeEdit(frame: GraphFrame, edit: GraphEdit, preview?: GraphItem) {
  const { graph, contents, canvas } = frame;
  const { id } = edit;
  const item = canvas.items.get(id) ?? preview;
  if (!item) return;
  switch (edit.kind) {
    case "draw-line":
    case "add":
      return proposedAddition(frame, item, [edit.choice]);
    case "add-rows":
      return proposedBatch(frame, item, edit.additions);
    case "incoming":
      return expandGraphBranch(graph, item, [edit.page]);
    case "restore":
      return restoreGraphInput(graph, edit.key);
    case "unpin": {
      if (!canvas.indirect?.has(edit.key)) return;
      const drawnWitnesses = new Set(graph.drawnWitnesses);
      if (drawnWitnesses.delete(edit.key)) return { ...graph, drawnWitnesses };
      return;
    }
    case "remove-card":
      return cutGraph(graph, { node: id });
    case "remove-selection":
      return cutGraph(graph, { nodes: edit.nodes });
    case "remove-connection":
      return cutGraph(graph, { uses: [edit.use] });
    case "remove-group":
      return matchesGroup(frame, edit)
        ? cutGraph(graph, { uses: edit.uses })
        : undefined;
    case "remove-reference":
      return collapseGraphBranch(graph, id, "down", contents, canvas, [edit.choice]);
    case "collapse-up":
      return collapseGraphBranch(graph, id, "up", contents, canvas);
    case "collapse-down":
      return collapseGraphBranch(graph, id, "down", contents, canvas, edit.choices);
    case "hide":
      return hideOtherBranches(graph, id, contents, canvas);
  }
}

export function planRemoval(frame: GraphFrame, edit: RemovalEdit) {
  const graph = proposeEdit(frame, edit);
  if (!graph) return;
  const whole =
    edit.kind === "remove-card" ||
    edit.kind === "remove-selection" ||
    edit.kind === "remove-connection" ||
    edit.kind === "remove-group";
  const effects = removalEffects(frame, graph, edit.id, whole);
  return { version: frame.version, anchor: frame.branch?.anchor, graph, edit, effects };
}
export type RemovalPlan = NonNullable<ReturnType<typeof planRemoval>>;

function extraInputs(
  frame: GraphFrame,
  graph: GraphModel,
  destinations: ReadonlySet<string | undefined>,
) {
  const contents = graphContents(graph);
  const next = canvasProgression(contents);
  const alternatives = new Set(
    [...next.relations.values()].filter((e) => e.alternative).map((e) => e.source),
  );
  const names: string[] = [],
    options: string[] = [];
  for (const [key, peer] of next.items) {
    if (destinations.has(key) || isJoin(peer)) continue;
    if (!frame.canvas.items.has(key))
      (alternatives.has(key) ? options : names).push(peer.label);
  }
  return [
    names.length ? "Also adds " + names.join(", ") : "",
    options.length ? "Also adds alternatives · " + options.join(" or ") : "",
  ]
    .filter(Boolean)
    .join(" · ");
}

// Match editable occurrences across every leg, even when both cards survive.
// Check the semantic result before suppressing redundant prerequisites.
function occurrences(contents: GraphFrame["canvas"]) {
  const uses = new Set<string>();
  for (const edge of contents.relations.values()) {
    const ids = editableUses(edge);
    if (!ids.length) uses.add("edge:" + edge.id);
    for (const id of ids) uses.add("use:" + id);
  }
  return uses;
}
export function outsideLoss(
  frame: GraphFrame,
  next: GraphFrame["contents"],
  nodes: Set<string>,
) {
  if (!frame.branch) return;
  const { shown } = frame.branch;
  const cards = [...nodes].filter((id) => !shown.items.has(id)).length;
  const keep = occurrences(next);
  const visible = occurrences(shown);
  const lines = [...occurrences(frame.canvas)].filter(
    (id) => !visible.has(id) && !keep.has(id),
  ).length;
  const what = [
    cards && (cards === 1 ? "1 card" : cards + " cards"),
    lines && (lines === 1 ? "1 connection" : lines + " connections"),
  ].filter(Boolean);
  if (what.length)
    return "Outside this branch, this removes " + what.join(" and ") + ".";
}

export function removalEffects(
  frame: GraphFrame,
  graph: GraphModel,
  id: string,
  whole: boolean,
) {
  const contents = graphContents(graph);
  const next = canvasProgression(contents);
  const nodes = new Set<string>(),
    edges = new Set<string>();
  const repeated = new Set<string>();
  const labels = new Set<string>();
  for (const item of frame.canvas.items.values()) {
    if (labels.has(item.label)) repeated.add(item.label);
    labels.add(item.label);
  }
  function label(key: string) {
    const item = frame.canvas.items.get(key)!;
    const context = repeated.has(item.label) && (item.distinction || item.visitLabel);
    return context ? item.label + " · " + context : item.label;
  }
  const removed: string[] = [],
    retained = new Set<string>();
  function lost(key: string) {
    const item = frame.canvas.items.get(key);
    if (!item || isJoin(item)) return;
    if (!next.items.has(key)) {
      nodes.add(key);
      removed.push(label(key));
    }
  }
  for (const key of frame.canvas.items.keys()) lost(key);
  for (const edge of frame.canvas.relations.values()) {
    const peer = next.relations.get(edge.id);
    if (peer) {
      const uses = new Set(relationUses(peer));
      if (relationUses(edge).every((key) => uses.has(key))) continue;
    }
    edges.add(edge.id);
    for (const key of [edge.source, edge.target]) {
      const item = next.items.get(key);
      if (item && key !== id && !isJoin(item) && !nodes.has(key))
        retained.add(label(key));
    }
  }
  const inputs = [...(graph.hidden ?? [])]
    .filter(([key]) => !frame.graph.hidden?.has(key))
    .map(([, v]) => v);
  const hidden = new Map(
    inputs.filter((v) => !nodes.has(v.source)).map((v) => [v.source, v.label]),
  );
  const outside = outsideLoss(frame, contents, nodes);
  const wider =
    !!outside ||
    removed.length > 1 ||
    inputs.length > 0 ||
    edges.size > 1 ||
    (whole && !!frame.canvas.items.get(id)?.arrivals?.slice(1).length);
  const text = [
    removed.length ? "Removes " + removed.join(", ") : "Removes this connection",
    outside ?? "",
    hidden.size ? "Hides input · " + [...hidden.values()].join(", ") : "",
    inputs.length ? "Prerequisite rules stay unchanged." : "",
    retained.size ? "Keeps " + [...retained].join(", ") : "",
  ].filter(Boolean);
  return {
    wider,
    text,
    nodes,
    edges,
    removed,
    hidden: inputs.map((v) => v.label),
    retained,
  };
}
