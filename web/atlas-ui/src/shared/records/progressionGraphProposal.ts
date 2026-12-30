import {
  addGraphChoices,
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
import type { GraphFrame } from "./progressionGraphTransition";
import { inspectorRowNode, type InspectedChoice } from "./progressionGraphInspection";

export type GraphAddition = {
  id: string;
  owner: ProgressionTarget;
  preview?: GraphItem;
  direction: GraphDirection;
  row: InspectedChoice;
};

export function removableCard(frame: GraphFrame, id: string) {
  return removableNode(frame.graph, id, frame.canvas.items.get(id));
}

export function proposedAddition(
  frame: GraphFrame,
  item: GraphItem,
  choices: readonly GraphChoice[],
) {
  const painted = choiceConnectors(frame.canvas);
  const missing = choices
    .map((c) => placedPrerequisite(frame.graph, c))
    .filter((c) => frame.graph.excluded?.has(c.id) || !choiceConnector(painted, c));
  return missing.length ? addGraphChoices(frame.graph, item, missing) : undefined;
}
// Resolve every requested use against the same drawing. In particular a
// newly supplied sibling must never become an independent origin by accident.
export function proposedBatch(frame: GraphFrame, additions: readonly GraphAddition[]) {
  const painted = choiceConnectors(frame.canvas);
  const owners = new Map<string, Map<string, GraphChoice>>();
  const items = new Map<string, GraphItem>();
  for (const { id, row, preview } of additions) {
    const item = frame.canvas.items.get(id) ?? preview;
    if (!item || row.connector || row.via || row.represented) return;
    items.set(id, item);
    const resolved = (row.occurrences ?? [row.choice])
      .flatMap((c) => c.variants ?? [c])
      .map((c) => placedPrerequisite(frame.graph, c))
      .filter(
        (c) =>
          !isComparison(c) &&
          (frame.graph.excluded?.has(c.id) || !choiceConnector(painted, c)),
      );
    if (!resolved.length) return;
    const uses = owners.get(id) ?? new Map<string, GraphChoice>();
    for (const c of resolved) uses.set(c.id, c);
    owners.set(id, uses);
  }
  let graph = frame.graph;
  for (const id of [...owners.keys()].sort()) {
    const uses = owners.get(id)!;
    // The picker emits rows in service order even when checks were made in
    // another order.
    const choices = [...uses.values()];
    graph = addGraphChoices(graph, items.get(id)!, choices, true, frame.graph) ?? graph;
  }
  if (graph !== frame.graph) return graph;
}

export function addedBatchInputs(
  frame: GraphFrame,
  additions: readonly GraphAddition[],
) {
  const graph = proposedBatch(frame, additions);
  if (!graph) return;
  const destinations = new Set(
    additions.map(({ row, direction }) => inspectorRowNode(row, direction)),
  );
  return extraInputs(frame, graph, destinations);
}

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
  const wider =
    removed.length > 1 ||
    inputs.length > 0 ||
    edges.size > 1 ||
    (whole && !!frame.canvas.items.get(id)?.arrivals?.slice(1).length);
  const text = [
    removed.length ? "Removes " + removed.join(", ") : "Removes this connection",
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
