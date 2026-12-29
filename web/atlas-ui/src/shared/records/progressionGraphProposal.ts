import { displayGraph } from "./progressionGraphDisplay";
import {
  addGraphChoices,
  choiceConnector,
  choiceConnectors,
  placedPrerequisite,
  graphContents,
  canvasProgression,
  isJoin,
  type GraphItem,
  type GraphChoice,
  type GraphModel,
} from "./progressionGraphModel";
import type { GraphFrame } from "./progressionGraphTransition";
import { inspectorRowNode, type InspectedChoice } from "./progressionGraphInspection";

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
export function addedInputs(
  frame: GraphFrame,
  id: string,
  row: InspectedChoice,
  direction: "up" | "down",
) {
  const item = frame.canvas.items.get(id);
  if (!item || row.connector || row.via) return;
  const graph = proposedAddition(frame, item, row.occurrences ?? [row.choice]);
  if (!graph) return;
  const destination = inspectorRowNode(row, direction);
  const contents = graphContents(graph);
  const next = canvasProgression(contents);
  const alternatives = new Set(
    [...next.relations.values()].filter((e) => e.alternative).map((e) => e.source),
  );
  const names: string[] = [],
    options: string[] = [],
    separate: string[] = [];
  const drawing = frame.homes?.size
    ? displayGraph(graph, contents, next, frame.origin, frame.homes)
    : undefined;
  for (const [key, peer] of next.items) {
    if (key === destination || isJoin(peer)) continue;
    if (!frame.canvas.items.has(key))
      (alternatives.has(key) ? options : names).push(peer.label);
    else if (
      frame.homes?.has(key) &&
      drawing?.items.has(key) &&
      !frame.layout.nodes.some((n) => n.id === key)
    )
      separate.push(peer.label);
  }
  return [
    names.length ? "Also adds " + names.join(", ") : "",
    options.length ? "Also adds alternatives · " + options.join(" or ") : "",
    separate.length ? "Shows separately · " + separate.join(", ") : "",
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
  const drawing = displayGraph(graph, contents, next, frame.origin, frame.homes);
  const nodes = new Set<string>(),
    edges = new Set<string>();
  const removed: string[] = [],
    regrouped: string[] = [],
    retained = new Set<string>();
  function lost(key: string) {
    const item = frame.canvas.items.get(key);
    if (!item || isJoin(item)) return;
    if (!next.items.has(key)) {
      nodes.add(key);
      removed.push(item.label);
    } else if (
      !drawing.items.has(key) &&
      (frame.layout.nodes.some((n) => n.id === key) ||
        (frame.homes?.get(key)?.placement === "return" &&
          drawing.homes?.get(key)?.placement !== "return"))
    ) {
      nodes.add(key);
      regrouped.push(item.label);
    }
  }
  for (const key of frame.canvas.items.keys()) lost(key);
  for (const edge of frame.canvas.relations.values()) {
    const peer = next.relations.get(edge.id);
    if (
      peer &&
      peer.access?.length === edge.access?.length &&
      peer.witnesses?.length === edge.witnesses?.length &&
      peer.contributions?.length === edge.contributions?.length
    )
      continue;
    edges.add(edge.id);
    for (const key of [edge.source, edge.target]) {
      const item = next.items.get(key);
      if (item && key !== id && !isJoin(item) && !nodes.has(key))
        retained.add(item.label);
    }
  }
  const hidden = [...(graph.hidden ?? [])]
    .filter(([key]) => !frame.graph.hidden?.has(key))
    .map(([, v]) => v.label);
  const wider =
    removed.length > 1 ||
    regrouped.length > 0 ||
    hidden.length > 0 ||
    edges.size > 1 ||
    (whole && !!frame.canvas.items.get(id)?.arrivals?.slice(1).length);
  const text = [
    removed.length ? "Removes " + removed.join(", ") : "Removes this connection",
    regrouped.length ? "Returns to group · " + regrouped.join(", ") : "",
    hidden.length ? "Hides input · " + hidden.join(", ") : "",
    retained.size ? "Keeps " + [...retained].join(", ") : "",
  ].filter(Boolean);
  return { wider, text, nodes, edges };
}
