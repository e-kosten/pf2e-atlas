import {
  isJoin,
  relationUses,
  type GraphContents,
  type GraphDirection,
  type GraphPath,
  type GraphRelation,
} from "./progressionGraphModel";
import { connectionStyles, connectionTreatment } from "./progressionGraphPresentation";

type Route = NonNullable<GraphRelation["access"]>[number];
type Arc = {
  edge: GraphRelation;
  route?: Route;
  from?: string;
  to?: string;
  draw?: string;
  startsOffer?: boolean;
};
type Index = {
  up: Map<string, Arc[]>;
  down: Map<string, Arc[]>;
  contributions: Map<string, Arc[]>;
};
const indexes = new WeakMap<GraphContents, Index>();
function indexOf(canvas: GraphContents) {
  const cached = indexes.get(canvas);
  if (cached) return cached;
  const index: Index = { up: new Map(), down: new Map(), contributions: new Map() };
  function put(map: Map<string, Arc[]>, key: string, arc: Arc) {
    const entries = map.get(key);
    if (entries) entries.push(arc);
    else map.set(key, [arc]);
  }
  function insert(arc: Arc) {
    put(index.up, arc.edge.target, arc);
    put(index.down, arc.edge.source, arc);
    if (arc.draw) put(index.contributions, arc.draw, arc);
  }
  // The first leg of a split offer carries its draw id. Read the
  // predecessor from the authored second leg before walking either way.
  const via = new Map<string, GraphPath>();
  for (const edge of canvas.relations.values())
    for (const { path } of edge.access ?? []) if (path?.via) via.set(path.id, path);
  for (const edge of canvas.relations.values()) {
    if (edge.reference) continue;
    if (!edge.accessOnly || !edge.access?.length) insert({ edge });
    for (const [i, route] of (edge.access ?? []).entries()) {
      const path = route.path;
      const proof = path?.drawnPathId
        ? via.get(path.drawnPathId)?.evidence
        : path?.evidence;
      const draw = edge.contributions?.[i]?.id;
      const from =
        path?.anchor === edge.source && path.inputOffer
          ? path.inputOffer
          : proof?.kind === "offer" && !path?.via
            ? proof.predecessor
            : proof?.step.offer;
      insert({
        edge,
        route,
        from,
        to: path?.viaOffer ?? proof?.step.offer,
        draw,
        startsOffer: proof?.kind === "offer" && !path?.via && !from,
      });
    }
  }
  indexes.set(canvas, index);
  return index;
}

// A visual segment is not a path. Keep the qualifying routes on each segment
// rather than inferring an induced subgraph from the retained endpoints.
export function branchAt(
  canvas: GraphContents,
  anchor: string,
): GraphContents | undefined {
  const item = canvas.items.get(anchor);
  if (!item || isJoin(item)) return;
  const index = indexOf(canvas);
  const nodes = new Set([anchor]);
  const keep = new Map<GraphRelation, Set<Route | undefined>>();
  function retain({ edge, route }: Arc) {
    nodes.add(edge.source);
    nodes.add(edge.target);
    let set = keep.get(edge);
    if (!set) keep.set(edge, (set = new Set()));
    set.add(route);
  }
  for (const dir of ["up", "down"] as const) {
    const up = dir === "up";
    const queue: { id: string; offer?: string | null; draw?: string }[] = [
      { id: anchor },
    ];
    const seen = new Set<string>();
    for (const { id, offer, draw } of queue) {
      const key = JSON.stringify([id, offer ?? (offer === null ? false : true), draw]);
      if (seen.has(key)) continue;
      seen.add(key);
      for (const arc of index[dir].get(id) ?? []) {
        const { edge, from, to } = arc;
        // A contributed result constrains sibling legs. A real provider
        // can still have ordinary prerequisites of its own.
        if (draw && arc.draw !== draw && (!up || !!arc.draw)) continue;
        const input = up ? to : from;
        if (offer && input && offer !== input) continue;
        if (!up && offer && arc.startsOffer) continue;
        if (up && offer === null && to) continue;
        retain(arc);
        if (arc.draw) {
          for (const leg of index.contributions.get(arc.draw)!) retain(leg);
        }
        const next = up ? edge.source : edge.target;
        const internal =
          arc.draw && (up ? edge.leg === "result" : edge.leg !== "result");
        queue.push({
          id: next,
          offer: up ? (arc.startsOffer ? null : from) : to,
          draw: internal ? arc.draw : undefined,
        });
      }
    }
  }
  // Complete downstream expressions, without walking the siblings' own sources.
  for (const id of nodes) {
    if (isJoin(canvas.items.get(id)!)) {
      for (const arc of index.up.get(id) ?? []) retain(arc);
    }
  }
  if (!keep.size) {
    for (const edge of canvas.relations.values()) {
      if (edge.reference && (edge.source === anchor || edge.target === anchor)) {
        nodes.add(edge.source);
        nodes.add(edge.target);
      }
    }
  }
  const relations = new Map<string, GraphRelation>();
  let partial = false;
  for (const edge of canvas.relations.values()) {
    if (edge.reference) {
      if (nodes.has(edge.source) && nodes.has(edge.target))
        relations.set(edge.id, edge);
      continue;
    }
    const routes = keep.get(edge);
    if (!routes) continue;
    const access = edge.access?.filter((r) => routes.has(r));
    const core = routes.has(undefined);
    if (access?.length === edge.access?.length && (edge.accessOnly || core)) {
      relations.set(edge.id, edge);
      continue;
    }
    partial = true;
    relations.set(edge.id, {
      ...edge,
      access: access?.length ? access : undefined,
      contributions: edge.contributions?.filter((_, i) => routes.has(edge.access?.[i])),
      ...(!core
        ? {
            accessOnly: true,
            witnesses: undefined,
            direct: undefined,
            qualified: undefined,
          }
        : {}),
    });
  }
  if (
    !partial &&
    nodes.size === canvas.items.size &&
    relations.size === canvas.relations.size
  )
    return;
  return {
    items: new Map([...canvas.items].filter(([id]) => nodes.has(id))),
    relations,
  };
}

export function editableUses(edge: GraphRelation) {
  return edge.contributions?.length
    ? [...new Set(edge.contributions.map((c) => c.id))]
    : relationUses(edge);
}

export type GraphPeer = {
  id: string;
  direction: GraphDirection;
  labels: Set<string>;
  paths: Map<string, GraphPath>;
  edges: Set<string>;
};
export function directPeers(
  canvas: GraphContents,
  id: string,
  direction: GraphDirection,
) {
  const index = indexOf(canvas);
  const peers = new Map<string, GraphPeer>();
  const queue: [string, string?][] = [[id]];
  const seen = new Set<string>();
  for (const [node, join] of queue) {
    if (seen.has(node)) continue;
    seen.add(node);
    for (const { edge, route } of index[direction].get(node) ?? []) {
      const next = direction === "up" ? edge.source : edge.target;
      if (next === id) continue;
      const item = canvas.items.get(next)!;
      if (isJoin(item)) {
        queue.push([
          next,
          [join, item.kind === "all_of" ? "ALL" : "ANY"].filter(Boolean).join(" · "),
        ]);
        continue;
      }
      let peer = peers.get(next);
      if (!peer) {
        peer = {
          id: next,
          direction,
          labels: new Set(),
          paths: new Map(),
          edges: new Set(),
        };
        peers.set(next, peer);
      }
      peer.labels.add(
        [connectionStyles[connectionTreatment(edge)].label, join]
          .filter(Boolean)
          .join(" · "),
      );
      peer.edges.add(edge.id);
      if (route?.path) peer.paths.set(route.path.id, route.path);
    }
  }
  return [...peers.values()];
}
