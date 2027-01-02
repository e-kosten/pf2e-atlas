import type {
  DisplayGraph,
  DisplayItem,
  DisplayRelation,
} from "./progressionGraphDisplay";
import type { ProgressionRoute } from "./progressionRoute";
import { isJoin } from "./progressionGraphModel";
import {
  describeAccess,
  cardContext,
  connectionRoles,
  connectionTreatment,
  connectionStyles,
} from "./progressionGraphPresentation";

export type GraphPoint = { x: number; y: number };
export type ProgressionNode = {
  id: string;
  data: DisplayItem;
  position: GraphPoint;
  size: CardSize;
  ariaLabel: string;
};
export type ProgressionEdge = DisplayRelation & {
  ariaLabel: string;
  arrow: boolean;
  sourceHandle?: Side;
  targetHandle?: Side;
  data?: { route?: GraphPoint[]; targetOffset?: number };
};
export type GraphLayout = { nodes: ProgressionNode[]; edges: ProgressionEdge[] };

export type CardSize = {
  width: number;
  height: number;
  /** Per-card hit boxes stay in physical display coordinates for the camera. */
  memberBoxes?: ReadonlyMap<string, Box>;
  columns?: number;
  /** Other measured stack shapes available during placement only. */
  shapes?: readonly CardSize[];
};
export type Box = GraphPoint & CardSize;
export type Side = "up" | "down" | "left" | "right";
export const edgeStyle = {
  cornerRadius: 6,
  strokeWidth: 1.5,
  arrowLength: 5,
  arrowHalfWidth: 4,
  arrowGap: 3,
};
const arrowApproach = Math.ceil(
  edgeStyle.cornerRadius +
    edgeStyle.strokeWidth +
    edgeStyle.arrowLength +
    edgeStyle.arrowGap +
    2,
);
const edgeClearance = 6;
const accessPortSpacing = 13;
const lanePitch = 12;
export const denseInputCount = 5;

export function inputExtent(count: number) {
  return accessPortSpacing * (count - 1) + 18;
}

export function inputGap(count: number, centered = true) {
  const lanes = centered ? Math.floor((count - 1) / 2) : count - 1;
  return 2 * arrowApproach + lanes * lanePitch;
}

export function accessFans<T extends DisplayRelation>(relations: T[]) {
  const targets = new Set(
    relations
      .filter((edge) => edge.access || edge.group?.role === "providers")
      .map(({ target }) => target),
  );
  const fans = new Map<string, T[]>();
  for (const edge of relations) {
    if (edge.reference || !targets.has(edge.target)) continue;
    const entries = fans.get(edge.target) ?? [];
    entries.push(edge);
    fans.set(edge.target, entries);
  }
  return fans;
}

function roomForAccessPorts(graph: DisplayGraph, sizes: ReadonlyMap<string, CardSize>) {
  const adjusted = new Map(sizes);
  for (const [target, edges] of accessFans([...graph.relations.values()])) {
    const size = sizes.get(target)!;
    if (edges.length < 2) continue;
    const width = inputExtent(edges.length);
    if (width > size.width) adjusted.set(target, { ...size, width });
  }
  return adjusted;
}

export type LayoutChange = "up" | "down" | "collapse" | "hide" | "reflow";

export function connectorTarget(route: GraphPoint[], arrow: boolean): GraphPoint {
  const target = route[route.length - 1];
  const approach = route[route.length - 2];
  const distance = Math.hypot(approach.x - target.x, approach.y - target.y);
  const trim = arrow && distance ? Math.min(edgeStyle.arrowGap / distance, 0.5) : 0;
  return {
    x: target.x + (approach.x - target.x) * trim,
    y: target.y + (approach.y - target.y) * trim,
  };
}

export class NoPlacement extends Error {}

export async function layoutProgression(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, CardSize>,
  previous?: GraphLayout,
  anchor?: string,
  change: LayoutChange = "down",
  spacing?: number,
  center?: GraphPoint,
  current = () => true,
): Promise<GraphLayout> {
  sizes = roomForAccessPorts(graph, sizes);
  const previousBoxes = new Map(
    previous?.nodes.map((node) => [node.id, { ...node.position, ...node.size }]),
  );
  const pinned = center
    ? { ...center, width: 0, height: 0 }
    : anchor
      ? previousBoxes.get(anchor)
      : undefined;
  const boxes = new Map<string, Box>();
  for (const [id, size] of sizes) {
    const old = previousBoxes.get(id);
    const item = graph.items.get(id);
    if (!item) continue;
    if (center && id === anchor) {
      boxes.set(id, {
        x: center.x - size.width / 2,
        y: center.y - size.height / 2,
        ...size,
      });
    } else if (old) {
      // Stacks grow away from their shared stroke, preserving the attachment.
      const face =
        item.kind !== "group" || item.role === "schedule"
          ? 0.5
          : item.role === "providers"
            ? 1
            : 0;
      boxes.set(id, {
        x: old.x + (old.width - size.width) / 2,
        y: old.y + (old.height - size.height) * face,
        ...size,
      });
    }
  }
  // A fresh reflow must also assign fresh ports to any cards that stayed in place.
  const previousEdges = change === "reflow" ? undefined : previous?.edges;
  const render = (positions: Map<string, Box>) =>
    renderLayout(graph, positions, previousBoxes, previousEdges);

  if (!previous || !anchor || !pinned || change === "hide" || change === "reflow") {
    const initial = await elkPositions(graph, sizes, undefined, spacing);
    if (pinned && anchor && initial.has(anchor))
      alignPositions(initial, anchor, pinned);
    return render(initial);
  }

  // A former member may now occupy part of its old stack, or a stack
  // may have grown into its neighbor. Move just the intersecting boxes.
  const edited = boxes.get(anchor);
  if (edited && (!previousBoxes.has(anchor) || edited.memberBoxes)) {
    separateAround(boxes, edited);
  }
  const added = [...graph.items.keys()].filter((id) => !boxes.has(id));
  const width = typicalCard(graph, sizes, "width");
  const height = typicalCard(graph, sizes, "height");
  const links = graphNeighbors(graph);
  const component = new Set([anchor]);
  for (const id of component)
    for (const other of links.get(id) ?? []) component.add(other);

  const seeds = new Set([anchor, ...added, ...collidingCards(boxes)]);
  let proposed: Map<string, Box> | undefined;
  let nearby: Map<string, Box> | undefined = boxes;
  const around =
    change === "up" && added.length && addProviders(graph, boxes, sizes, added, anchor);
  if (around) nearby = around;
  else if (added.length) {
    proposed = await placement(
      graph,
      sizes,
      new Set([anchor, ...added]),
      anchor,
      pinned,
    );
    if (!current()) throw new NoPlacement();
    proposed?.delete(anchor);
    if (proposed) {
      const limit =
        added.length === 1
          ? Math.max(width * 2.5, (boxes.get(anchor)?.width ?? 0) + cardClearance * 2)
          : width;
      const leaf = added.length === 1 && change === "down" && proposed.get(added[0]);
      const rowLimit =
        leaf && edited
          ? alignSibling(graph, boxes, anchor, edited, leaf, limit)
          : limit;
      for (const [id, box] of boxes)
        if ([...proposed.values()].some((other) => overlaps(box, other))) seeds.add(id);
      nearby = fitNewCards(
        boxes,
        proposed,
        limit,
        change === "collapse" ? 0 : change === "up" ? -1 : 1,
        rowLimit,
      );
    } else {
      nearby = undefined;
    }
  }

  const oldRoutes = measuredRoutes(previous.edges, previousBoxes);
  const inspect = (positions: Map<string, Box>) => {
    if (collidingCards(positions).size || positions.size !== graph.items.size) return;
    const layout = render(positions);
    const routes = measuredRoutes(layout.edges, positions);
    const outside = new Set(
      !nearby && proposed
        ? added.filter(
            (id) => Math.abs(positions.get(id)!.x - proposed.get(id)!.x) > width,
          )
        : [],
    );
    return { layout, ...placementIssues(routes, oldRoutes, outside, width) };
  };
  let best = nearby && inspect(nearby);

  if (change === "collapse" && best) {
    const removed = [...previousBoxes].flatMap(([id, box]) =>
      graph.items.has(id) ? [] : [box],
    );
    const gaps = collapseGaps(graph, boxes, removed, width, height);
    if (!gaps.length) return best.layout;
    for (const { source, target } of gaps) {
      seeds.add(source);
      seeds.add(target);
    }
    const ids = localCards(graph, links, seeds);
    const compact = await placeAmongFixed(graph, sizes, boxes, ids, anchor, pinned);
    const next = compact && inspect(compact);
    if (
      next &&
      gaps.some(({ source, target }) =>
        closesGap(
          boxes.get(source)!,
          boxes.get(target)!,
          compact!.get(source)!,
          compact!.get(target)!,
          width,
          height,
        ),
      ) &&
      withinMovementBudget(compact!, previousBoxes, width) &&
      introducesNoProblems(next, best)
    ) {
      return next.layout;
    }
    return best.layout;
  }

  if (best && !hasIssues(best)) return best.layout;
  if (best) {
    for (const id of best.stranded.keys()) {
      const { source, target } = graph.relations.get(id)!;
      seeds.add(source);
      seeds.add(target);
    }
    for (const pair of best.crossings.values()) {
      for (const edge of pair) {
        seeds.add(edge.source);
        seeds.add(edge.target);
      }
    }
  }
  const neighborhood = localCards(graph, links, seeds);
  // A neighborhood that includes the entire component is a full reflow.
  if ([...component].some((id) => !neighborhood.has(id))) {
    const local = await placeAmongFixed(
      graph,
      sizes,
      boxes,
      neighborhood,
      anchor,
      pinned,
    );
    const next = local && inspect(local);
    if (next && (!best || improvesPlacement(next, best, width))) best = next;
    if (best && !hasIssues(best)) return best.layout;
  }

  if (!current()) throw new NoPlacement();
  const full = await placeAmongFixed(graph, sizes, boxes, component, anchor, pinned);
  if (full && (!best || withinMovementBudget(full, previousBoxes, width))) {
    const next = inspect(full);
    if (next && (!best || improvesPlacement(next, best, width))) return next.layout;
  }
  if (best) return best.layout;

  // A separate comparison may occupy all the space beside the pinned
  // card. Let ELK pack the components together before giving up.
  if (component.size < graph.items.size) {
    const packed = await elkPositions(graph, sizes);
    alignPositions(packed, anchor, pinned);
    return renderLayout(graph, packed, previousBoxes);
  }

  // If ELK cannot fit a legal candidate, leave the prior frame usable on retry.
  throw new NoPlacement("Unable to arrange this progression branch.");
}

const cardClearance = 10;

function typicalCard(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, CardSize>,
  axis: "width" | "height",
) {
  const values = [...graph.items]
    .filter(([, item]) => item.kind === "record")
    .map(([id]) => sizes.get(id)![axis])
    .sort((a, b) => a - b);
  return values[Math.floor(values.length / 2)] ?? 1;
}

function overlaps(a: Box, b: Box) {
  return (
    a.x < b.x + b.width + cardClearance &&
    a.x + a.width + cardClearance > b.x &&
    a.y < b.y + b.height + cardClearance &&
    a.y + a.height + cardClearance > b.y
  );
}

function collidingCards(boxes: Map<string, Box>) {
  const collisions = new Set<string>();
  const entries = [...boxes];
  for (const [index, [id, box]] of entries.entries()) {
    for (let other = index + 1; other < entries.length; other++) {
      const [otherId, otherBox] = entries[other];
      if (!overlaps(box, otherBox)) continue;
      collisions.add(id);
      collisions.add(otherId);
    }
  }
  return collisions;
}

// Sweep outwards in logical row order. Only a chain of actual collisions
// propagates displacement. The normal routing checks still decide legality.
function separateAround(boxes: Map<string, Box>, fixed: Box) {
  const center = (b: Box) => b.x + b.width / 2;
  const placed = [fixed];
  for (const box of [...boxes.values()]
    .filter((b) => b !== fixed)
    .sort(
      (a, b) =>
        Math.abs(center(a) - center(fixed)) - Math.abs(center(b) - center(fixed)),
    )) {
    const before = center(box) < center(fixed);
    for (const obstacle of placed) {
      if (overlaps(box, obstacle))
        box.x = before
          ? obstacle.x - cardClearance - box.width
          : obstacle.x + obstacle.width + cardClearance;
    }
    placed.push(box);
  }
}

// A stack and the explicit exceptions around it often join an existing
// path. Keep that path in the middle and add the widest boxes to opposite
// sides first. Only ordinary single-edge inputs can use this shortcut.
function addProviders(
  graph: DisplayGraph,
  boxes: Map<string, Box>,
  sizes: ReadonlyMap<string, CardSize>,
  added: string[],
  anchor: string,
) {
  const inputs = [...graph.relations.values()].filter((e) => e.target === anchor);
  if (
    !inputs.some((e) => e.group?.role === "providers") ||
    !inputs.some((e) => boxes.has(e.source))
  )
    return;
  const sources = new Set(inputs.map((e) => e.source));
  if (
    !added.every((id) => sources.has(id)) ||
    [...graph.relations.values()].some(
      (e) =>
        added.includes(e.target) || (added.includes(e.source) && e.target !== anchor),
    )
  )
    return;
  const target = boxes.get(anchor)!;
  const center = target.x + target.width / 2;
  const end = target.y - inputGap(inputs.length, false);
  const result = new Map(boxes);
  let left = center,
    right = center;
  for (const id of sources) {
    const box = boxes.get(id);
    if (!box) continue;
    left = Math.min(left, box.x);
    right = Math.max(right, box.x + box.width);
    if (box.y + box.height > end) result.set(id, { ...box, y: end - box.height });
    for (const e of graph.relations.values()) {
      if (e.source !== id || e.target === anchor) continue;
      const sibling = boxes.get(e.target);
      if (!sibling || !overlaps(target, sibling)) continue;
      result.set(e.target, {
        ...sibling,
        x:
          sibling.x + sibling.width / 2 < center
            ? target.x - sibling.width - cardClearance
            : target.x + target.width + cardClearance,
        y: target.y,
      });
    }
  }
  for (const id of [...added].sort(
    (a, b) => sizes.get(b)!.width - sizes.get(a)!.width || a.localeCompare(b),
  )) {
    const size = sizes.get(id)!;
    const before = center - left <= right - center;
    const x = before ? left - 18 - size.width : right + 18;
    result.set(id, { ...size, x, y: end - size.height });
    if (before) left = x;
    else right = x + size.width;
  }
  return result;
}

// Try the existing row before moving its siblings or routing through them.
// A wide fan may extend beyond the ordinary search radius. Allow one more
// card at either end, without increasing the search depth for other rows.
function alignSibling(
  graph: DisplayGraph,
  boxes: Map<string, Box>,
  anchor: string,
  parent: Box,
  leaf: Box,
  limit: number,
) {
  const peers: Box[] = [];
  for (const edge of graph.relations.values()) {
    if (edge.source !== anchor || edge.reference || edge.alternative) continue;
    // A junction can sit farther along its connector than a retained card.
    // Aligning to it can push a reopened sibling beyond the current view.
    if (isJoin(graph.items.get(edge.target)!)) continue;
    const peer = boxes.get(edge.target);
    if (peer && peer.y >= parent.y + parent.height) peers.push(peer);
  }
  if (!peers.length) return limit;
  const nearest = peers.reduce((a, b) =>
    Math.abs(a.y - leaf.y) <= Math.abs(b.y - leaf.y) ? a : b,
  );
  if (Math.abs(nearest.y - leaf.y) > 2 * limit) return limit;
  leaf.y = nearest.y;
  const row = peers.filter((peer) => peer.y === leaf.y);
  if (row.length < 5) return limit;
  return Math.max(
    limit,
    ...row.map(
      (peer) =>
        Math.abs(peer.x - leaf.x) + Math.max(leaf.width, peer.width) + cardClearance,
    ),
  );
}

function fitNewCards(
  fixed: Map<string, Box>,
  added: Map<string, Box>,
  limit: number,
  verticalDirection: number,
  rowLimit: number,
) {
  const obstacles = [...fixed.values()];
  const vertical = new Set([0]);
  for (const box of added.values()) {
    for (const other of obstacles) {
      if (horizontalGap(box, other) >= limit + cardClearance) continue;
      vertical.add(
        verticalDirection > 0
          ? other.y + other.height + cardClearance - box.y
          : other.y - box.y - box.height - cardClearance,
      );
    }
  }
  const rows = [...vertical]
    .filter(
      (dy) => dy === 0 || (dy * verticalDirection > 0 && Math.abs(dy) <= 2 * limit),
    )
    .sort((a, b) => Math.abs(a) - Math.abs(b));
  for (const dy of rows) {
    const moved = [...added].map(
      ([id, box]) => [id, { ...box, y: box.y + dy }] as const,
    );
    const horizontal = new Set([0]);
    for (const [, box] of moved) {
      for (const other of obstacles) {
        if (verticalGap(box, other) >= cardClearance) continue;
        horizontal.add(other.x - box.x - box.width - cardClearance);
        horizontal.add(other.x + other.width + cardClearance - box.x);
      }
    }
    const shifts = [...horizontal]
      .filter((dx) => Math.abs(dx) <= (dy === 0 ? rowLimit : limit))
      .sort((a, b) => Math.abs(a) - Math.abs(b));
    for (const dx of shifts) {
      const candidate = moved.map(
        ([id, box]) => [id, { ...box, x: box.x + dx }] as const,
      );
      if (
        candidate.every(([, box]) => obstacles.every((other) => !overlaps(box, other)))
      )
        return new Map([...fixed, ...candidate]);
    }
  }
}

function graphNeighbors(graph: DisplayGraph) {
  const neighbors = new Map(
    [...graph.items.keys()].map((id) => [id, new Set<string>()]),
  );
  for (const { source, target } of graph.relations.values()) {
    neighbors.get(source)!.add(target);
    neighbors.get(target)!.add(source);
  }
  return neighbors;
}

function localCards(
  graph: DisplayGraph,
  neighbors: ReadonlyMap<string, Set<string>>,
  seeds: Set<string>,
) {
  const local = new Set(seeds);
  for (const id of seeds)
    for (const adjacent of neighbors.get(id) ?? []) local.add(adjacent);
  // Never move a join without including its input and output cards.
  for (const id of local) {
    if (isJoin(graph.items.get(id)!))
      for (const adjacent of neighbors.get(id) ?? []) local.add(adjacent);
  }
  return local;
}

async function placement(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, CardSize>,
  ids: Set<string>,
  anchor: string,
  pinned: Box,
) {
  const boxes = await elkPositions(graph, sizes, ids).catch(() => undefined);
  if (boxes?.size !== ids.size || !boxes.has(anchor)) return;
  alignPositions(boxes, anchor, pinned);
  return boxes;
}

async function placeAmongFixed(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, CardSize>,
  fixed: Map<string, Box>,
  ids: Set<string>,
  anchor: string,
  pinned: Box,
) {
  const proposal = await placement(graph, sizes, ids, anchor, pinned);
  if (!proposal) return;
  return new Map([...fixed, ...proposal]);
}

function horizontalGap(a: Box, b: Box) {
  return Math.max(0, a.x - (b.x + b.width), b.x - (a.x + a.width));
}

function verticalGap(a: Box, b: Box) {
  return Math.max(0, a.y - (b.y + b.height), b.y - (a.y + a.height));
}

function collapseGaps(
  graph: DisplayGraph,
  boxes: Map<string, Box>,
  removed: Box[],
  width: number,
  height: number,
) {
  return [...graph.relations.values()].filter(({ source, target }) => {
    const a = boxes.get(source);
    const b = boxes.get(target);
    if (!a || !b) return false;
    const horizontal = horizontalGap(a, b);
    const vertical = verticalGap(a, b);
    const x = Math.min(a.x + a.width, b.x + b.width);
    const y = Math.min(a.y + a.height, b.y + b.height);
    return removed.some(
      (box) =>
        (horizontal >= width &&
          box.x < x + horizontal &&
          box.x + box.width > x &&
          box.y < Math.max(a.y + a.height, b.y + b.height) &&
          box.y + box.height > Math.min(a.y, b.y)) ||
        (vertical >= height &&
          box.y < y + vertical &&
          box.y + box.height > y &&
          box.x < Math.max(a.x + a.width, b.x + b.width) &&
          box.x + box.width > Math.min(a.x, b.x)),
    );
  });
}

function closesGap(
  a: Box,
  b: Box,
  nextA: Box,
  nextB: Box,
  width: number,
  height: number,
) {
  const across = horizontalGap(a, b) - horizontalGap(nextA, nextB);
  const down = verticalGap(a, b) - verticalGap(nextA, nextB);
  return (across >= width && down >= 0) || (down >= height && across >= 0);
}

function withinMovementBudget(
  boxes: Map<string, Box>,
  previous: Map<string, Box>,
  width: number,
) {
  let moved = 0;
  let surviving = 0;
  for (const [id, box] of boxes) {
    const before = previous.get(id);
    if (!before) continue;
    surviving++;
    if (
      Math.hypot(
        box.x - before.x + (box.width - before.width) / 2,
        box.y - before.y + (box.height - before.height) / 2,
      ) > width
    )
      moved++;
  }
  return moved <= surviving / 2;
}

type MeasuredRoute = {
  edge: ProgressionEdge;
  points: GraphPoint[];
  segments: Segment[];
  span: number;
};

function measuredRoutes(edges: ProgressionEdge[], boxes: Map<string, Box>) {
  const routes = new Map<string, MeasuredRoute | undefined>();
  for (const edge of edges) {
    const points = edge.data?.route;
    // X6 chooses the geometry of fallback routes. They cannot prove a legibility gain.
    if (
      !points ||
      [...boxes].some(
        ([id, box]) => id !== edge.source && id !== edge.target && hitsBox(points, box),
      )
    ) {
      routes.set(edge.id, undefined);
      continue;
    }
    const xs = points.map(({ x }) => x);
    routes.set(edge.id, {
      edge,
      points,
      segments: segments(points),
      span: Math.max(...xs) - Math.min(...xs),
    });
  }
  return routes;
}

function routesCross(a: MeasuredRoute, b: MeasuredRoute) {
  return a.segments.some((v) =>
    b.segments.some(
      (w) =>
        v.vertical !== w.vertical &&
        v.start < w.lane &&
        w.lane < v.end &&
        w.start < v.lane &&
        v.lane < w.end,
    ),
  );
}

type RouteMap = ReturnType<typeof measuredRoutes>;
type PlacementIssues = {
  routes: RouteMap;
  crossings: Map<string, [ProgressionEdge, ProgressionEdge]>;
  stranded: Map<string, number>;
};

function placementIssues(
  routes: RouteMap,
  prior: RouteMap,
  outside: Set<string>,
  width: number,
): PlacementIssues {
  const crossings = new Map<string, [ProgressionEdge, ProgressionEdge]>();
  const stranded = new Map<string, number>();
  const measured = [...routes.values()].filter((route) => route !== undefined);
  for (const [index, route] of measured.entries()) {
    const { id, source, target } = route.edge;
    const before = prior.get(id);
    if (
      route.span > 3 * width &&
      (before
        ? route.span - before.span >= width
        : !prior.has(id) && (outside.has(source) || outside.has(target)))
    )
      stranded.set(id, route.span);

    for (let other = index + 1; other < measured.length; other++) {
      const peer = measured[other];
      const oldPeer = prior.get(peer.edge.id);
      if (
        (route.points === before?.points && peer.points === oldPeer?.points) ||
        (prior.has(id) && !before) ||
        (prior.has(peer.edge.id) && !oldPeer) ||
        !routesCross(route, peer) ||
        (before && oldPeer && routesCross(before, oldPeer))
      )
        continue;
      const key = JSON.stringify([id, peer.edge.id].sort());
      crossings.set(key, [route.edge, peer.edge]);
    }
  }
  return { routes, crossings, stranded };
}

// Reuse the same route tests when comparing different stack shapes,
// wrapped leaves and full placements. Old crossings alone are not a reason to move.
export function placementPenalty(previous: GraphLayout | undefined) {
  const routes = (layout: GraphLayout) =>
    measuredRoutes(
      layout.edges,
      new Map(layout.nodes.map((n) => [n.id, { ...n.position, ...n.size }])),
    );
  const prior: RouteMap = previous ? routes(previous) : new Map();
  return (layout: GraphLayout) => {
    const widths = layout.nodes
      .filter((n) => n.data.kind === "record")
      .map((n) => n.size.width)
      .sort((a, b) => a - b);
    const width = widths[Math.floor(widths.length / 2)] ?? 1;
    const issues = placementIssues(routes(layout), prior, new Set(), width);
    let changedRoutes = 0;
    for (const [id, route] of issues.routes) {
      const before = prior.get(id)?.points;
      if (!before || before === route?.points) continue;
      if (
        before.length !== route?.points.length ||
        route.points.some(
          (p, i) => Math.abs(p.x - before[i].x) > 1 || Math.abs(p.y - before[i].y) > 1,
        )
      )
        changedRoutes++;
    }
    return { issues: issues.crossings.size + issues.stranded.size, changedRoutes };
  };
}

function hasIssues(issues: PlacementIssues) {
  return issues.crossings.size > 0 || issues.stranded.size > 0;
}

function introducesNoProblems(next: PlacementIssues, before: PlacementIssues) {
  return (
    [...before.routes].every(([id, route]) => !route || next.routes.get(id)) &&
    [...next.crossings.keys()].every((key) => before.crossings.has(key)) &&
    [...next.stranded.keys()].every((key) => before.stranded.has(key))
  );
}

function improvesPlacement(
  next: PlacementIssues,
  before: PlacementIssues,
  width: number,
) {
  if (!introducesNoProblems(next, before)) return false;
  return (
    [...before.crossings].some(
      ([key, edges]) =>
        !next.crossings.has(key) && edges.every(({ id }) => next.routes.get(id)),
    ) ||
    [...before.stranded].some(
      ([id, span]) => span - (next.routes.get(id)?.span ?? Infinity) >= width,
    )
  );
}

export function describeRelation(
  graph: DisplayGraph,
  relation: DisplayRelation,
): ProgressionEdge {
  const provider = graph.items.get(relation.source)!;
  const source =
    relation.fromRow && provider.kind === "group"
      ? provider.members.find((m) => m.id === relation.fromRow)!.item
      : provider;
  const target = graph.items.get(relation.target)!;
  if (relation.group)
    return {
      ...relation,
      arrow: true,
      ariaLabel:
        source.label +
        " · " +
        target.label +
        " · " +
        relation.group.members.length +
        (relation.group.role === "schedule" ? " slots" : " connections"),
    };
  const requirement = relation.alternative
    ? `${source.label} is an alternative for ${target.label}`
    : `${source.label} is required by ${target.label}`;
  const treatment = connectionTreatment(relation);
  const describe = (route: ProgressionRoute) =>
    describeAccess(source.label, route, target.label);
  const routes = relation.contributions
    ? relation.contributions.map(({ route, contribution }) => {
        if (relation.leg === "input")
          return `${source.label} · ${contribution.input_label} · Contributes to ${target.label}`;
        if (relation.leg === "decision")
          return `${source.label} · ${target.label} with ${contribution.input.label}`;
        return `${describe(route)} with ${contribution.input.label}`;
      })
    : (relation.access
        ?.filter((route) => treatment !== "prerequisite" || route.kind !== "offer")
        .map(describe) ?? []);
  const labels = [
    ...new Set(
      relation.access?.flatMap(({ path }) => (path?.label ? [path.label] : [])),
    ),
  ];
  const roles = connectionRoles(relation);
  const types =
    treatment === "multiple"
      ? [roles.map((role) => connectionStyles[role].label).join(", ")]
      : [];
  return {
    ...relation,
    data: {},
    ariaLabel: relation.reference
      ? `${target.label} references ${source.label}`
      : [
          ...types,
          ...(relation.distinction ? [relation.distinction] : []),
          ...labels,
          ...(relation.accessOnly ? [] : [requirement]),
          ...new Set(routes),
        ].join(". "),
    arrow: !relation.reference && !isJoin(target),
  };
}

export function layoutNodes(graph: DisplayGraph, boxes: Map<string, Box>) {
  return [...graph.items].map(([id, data]): ProgressionNode => {
    const { x, y, width, height, memberBoxes, columns } = boxes.get(id)!;
    const context =
      data.kind === "group" ? data.members.length + " connections" : cardContext(data);
    return {
      id,
      data,
      position: { x, y },
      size: memberBoxes ? { width, height, memberBoxes, columns } : { width, height },
      ariaLabel: context ? `${data.label}, ${context}` : data.label,
    };
  });
}

function renderLayout(
  graph: DisplayGraph,
  boxes: Map<string, Box>,
  previousNodes: Map<string, Box>,
  previousEdges?: ProgressionEdge[],
): GraphLayout {
  const nodes = layoutNodes(graph, boxes);
  const edges = [...graph.relations.values()].map((relation) =>
    describeRelation(graph, relation),
  );
  const oldEdges = new Map(
    previousEdges
      ?.filter(({ source, target }) =>
        [source, target].every((id) => {
          const before = previousNodes.get(id);
          const after = boxes.get(id);
          return (
            before &&
            after &&
            before.x === after.x &&
            before.y === after.y &&
            before.width === after.width &&
            before.height === after.height
          );
        }),
      )
      .map((edge) => [edge.id, edge]),
  );
  const joins = new Set(nodes.filter(({ data }) => isJoin(data)).map(({ id }) => id));
  return { nodes, edges: routeEdges(edges, boxes, oldEdges, joins) };
}

/** Retry the failed edges first. Reassign the other ports too, since
 * the addition can invalidate a pair of previously valid connectors. */
export function reroute(layout: GraphLayout, conflict: string[]) {
  const boxes = new Map(layout.nodes.map((n) => [n.id, { ...n.position, ...n.size }]));
  const joins = new Set(layout.nodes.filter((n) => isJoin(n.data)).map((n) => n.id));
  const ordered = [...layout.edges].sort(
    (a, b) => Number(conflict.includes(b.id)) - Number(conflict.includes(a.id)),
  );
  const routed = routeEdges(ordered, boxes, new Map(), joins, true);
  const byId = new Map(routed.map((e) => [e.id, e]));
  return { nodes: layout.nodes, edges: layout.edges.map((e) => byId.get(e.id)!) };
}

/** ELK centers each layer on its largest card. A wide stack can leave
 * several card widths of empty space along a parallel extracted path.
 * Pull that path toward its provider only where its own lane is clear. */
export function packStackPaths(graph: DisplayGraph, layout: GraphLayout) {
  const suppliers = new Set(
    layout.edges.filter((e) => e.group?.role === "answers").map((e) => e.source),
  );
  if (!suppliers.size) return;
  const boxes = new Map(layout.nodes.map((n) => [n.id, { ...n.position, ...n.size }]));
  const moved = new Set<string>();
  for (const { id, data } of [...layout.nodes].sort(
    (a, b) => a.position.y - b.position.y,
  )) {
    if (data.kind !== "record") continue;
    const inputs = layout.edges.filter((e) => e.target === id);
    if (inputs.length !== 1) continue;
    const { source } = inputs[0];
    if (!suppliers.has(source) && !moved.has(source)) continue;
    const box = boxes.get(id)!;
    const parent = boxes.get(source)!;
    let top = parent.y + parent.height + 36;
    for (const other of boxes.values()) {
      if (
        other === box ||
        other.y >= box.y ||
        other.x + other.width + 12 <= box.x ||
        box.x + box.width + 12 <= other.x
      )
        continue;
      top = Math.max(top, other.y + other.height + 36);
    }
    if (top + 1 < box.y) {
      box.y = top;
      moved.add(id);
    }
  }
  if (!moved.size || collidingCards(boxes).size) return;
  return renderLayout(graph, boxes, new Map());
}

/** Wrap a broad row of new terminal siblings only when the spare depth
 * improves fit. Never disturb an established path to fill the viewport. */
export function packLeaves(
  graph: DisplayGraph,
  layout: GraphLayout,
  viewport: CardSize,
  anchor: string,
  previous?: GraphLayout,
) {
  const existing = new Set(previous?.nodes.map((n) => n.id));
  const parents = new Set(layout.edges.map((e) => e.source));
  const leaves = layout.nodes.filter(
    (n) =>
      !existing.has(n.id) &&
      !parents.has(n.id) &&
      n.id !== anchor &&
      n.data.kind === "record",
  );
  if (leaves.length < 5) return;
  const source = layout.edges.find((e) => e.target === leaves[0].id)?.source;
  const ids = new Set(leaves.map((n) => n.id));
  const incoming = layout.edges.filter((e) => ids.has(e.target));
  if (
    !source ||
    incoming.length !== leaves.length ||
    incoming.some((e) => e.source !== source || e.alternative || e.reference)
  )
    return;
  const boxes = new Map(layout.nodes.map((n) => [n.id, { ...n.position, ...n.size }]));
  const fit = () => {
    const all = [...boxes.values()];
    const w =
      Math.max(...all.map((b) => b.x + b.width)) - Math.min(...all.map((b) => b.x));
    const h =
      Math.max(...all.map((b) => b.y + b.height)) - Math.min(...all.map((b) => b.y));
    return Math.min(1, (viewport.width - 52) / w, (viewport.height - 52) / h);
  };
  const before = fit();
  if (before >= 0.9) return;
  const origin = boxes.get(source)!;
  const rowY = Math.min(...leaves.map((n) => n.position.y));
  if (rowY < origin.y + origin.height) return;
  const columns = Math.ceil(leaves.length / 2);
  const height = Math.max(...leaves.map((n) => n.size.height));
  const pitch = Math.max(...leaves.map((n) => n.size.width)) + 24;
  const left = origin.x + origin.width / 2 - (columns * pitch) / 2 + 12;
  leaves
    .sort((a, b) => a.position.x - b.position.x)
    .forEach((n, i) => {
      const b = boxes.get(n.id)!;
      b.x = left + (i % columns) * pitch;
      b.y = rowY + Math.floor(i / columns) * (height + 44);
    });
  if (fit() < before * 1.1 || collidingCards(boxes).size) return;
  return renderLayout(graph, boxes, new Map());
}

export function alignPositions(
  positions: Map<string, Box>,
  anchor: string,
  pinned: Box,
) {
  const from = positions.get(anchor)!;
  const x = pinned.x + (pinned.width - from.width) / 2 - from.x;
  const y = pinned.y + (pinned.height - from.height) / 2 - from.y;
  for (const [id, box] of positions)
    positions.set(id, { ...box, x: box.x + x, y: box.y + y });
}

async function elkPositions(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, CardSize>,
  ids: ReadonlySet<string> = new Set(graph.items.keys()),
  spacing?: number,
) {
  const { default: ELK } = await import("elkjs/lib/elk.bundled.js");
  const elk = new ELK();
  let layerGap = spacing ?? 36;
  for (const inputs of accessFans([...graph.relations.values()]).values()) {
    const count = inputs.filter((e) => ids.has(e.source) && ids.has(e.target)).length;
    if (count >= denseInputCount) layerGap = Math.max(layerGap, inputGap(count));
  }
  const { children } = await elk.layout({
    id: "progression",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": "DOWN",
      // Atlas routes the connectors after placement. Reserving a separate
      // orthogonal channel per edge pushes dense branches out of view.
      "elk.layered.spacing.edgeEdgeBetweenLayers": "1",
      ...(spacing
        ? { "elk.layered.considerModelOrder.strategy": "NODES_AND_EDGES" }
        : {}),
      "elk.spacing.nodeNode": "28",
      "elk.layered.spacing.nodeNodeBetweenLayers": String(layerGap),
    },
    children: [...ids].sort().map((id) => ({
      id,
      ...sizes.get(id)!,
    })),
    // ELK can break placement ties using input order. IDs stay stable across visits.
    edges: [...graph.relations.keys()].sort().flatMap((id) => {
      const { source, target } = graph.relations.get(id)!;
      return ids.has(source) && ids.has(target)
        ? [{ id, sources: [source], targets: [target] }]
        : [];
    }),
  });
  return new Map(
    children?.map(({ id, x, y }) => [
      id,
      {
        x: Math.round(x ?? 0),
        y: Math.round(y ?? 0),
        ...sizes.get(id)!,
      },
    ]),
  );
}

export function hitsBox(points: GraphPoint[], box: Box, padding = edgeClearance) {
  return points.slice(1).some((to, index) => {
    const from = points[index];
    return (
      Math.min(from.x, to.x) < box.x + box.width + padding &&
      Math.max(from.x, to.x) > box.x - padding &&
      Math.min(from.y, to.y) < box.y + box.height + padding &&
      Math.max(from.y, to.y) > box.y - padding
    );
  });
}

export function port(
  box: Box,
  side: Side,
  offset = 0,
  stub = 10,
): [GraphPoint, GraphPoint] {
  const x =
    box.x +
    (side === "left" ? 0 : side === "right" ? box.width : box.width / 2 + offset);
  const y =
    box.y +
    (side === "up" ? 0 : side === "down" ? box.height : box.height / 2 + offset);
  return [
    { x, y },
    {
      x: x + (side === "left" ? -stub : side === "right" ? stub : 0),
      y: y + (side === "up" ? -stub : side === "down" ? stub : 0),
    },
  ];
}

function joinPortOffsets(
  incoming: Map<string, ProgressionEdge[]>,
  boxes: Map<string, Box>,
) {
  const center = ({ x, width }: Box) => x + width / 2;
  const offsets = new Map<string, number>();
  for (const [target, edges] of incoming) {
    if (edges.length < 2) continue;
    const reach = Math.min(13, boxes.get(target)!.width / 2 - edgeStyle.strokeWidth);
    const inputs = edges
      .map(({ id, source }) => ({ id, center: center(boxes.get(source)!) }))
      .sort((a, b) => a.center - b.center);
    const targetCenter = center(boxes.get(target)!);
    const keepStraight =
      inputs.length === 2
        ? inputs.findIndex((input, index) => {
            const offset = input.center - targetCenter;
            return (
              Math.abs(offset) <= reach &&
              (index === 0 ? offset <= reach - 7 : offset >= 7 - reach)
            );
          })
        : inputs.findIndex((input) => input.center === targetCenter);
    for (const [index, input] of inputs.entries()) {
      let offset = (index / (inputs.length - 1) - 0.5) * 2 * reach;
      if (index === keepStraight) {
        offset = input.center - targetCenter;
      } else if (keepStraight >= 0 && inputs.length > 2) {
        const span =
          index < keepStraight ? keepStraight : inputs.length - 1 - keepStraight;
        offset = ((index - keepStraight) / span) * reach;
      }
      offsets.set(input.id, offset);
    }
  }
  return offsets;
}

type RoutedEdge = {
  sourceHandle: Side;
  targetHandle: Side;
  points: GraphPoint[];
  targetOffset: number;
  cost: number;
};

/** Each input gets its own port and bend. An outer input bends nearer the
 * target than the next one in, keeping their parallel runs well apart. */
export function orderedInputs(
  inputs: ProgressionEdge[],
  boxes: Map<string, Box>,
  face: "up" | "left" | "right",
  extra = 0,
) {
  const target = boxes.get(inputs[0].target)!;
  const exit = face === "up" ? "down" : face === "left" ? "right" : "left";
  const axis = face === "up" ? "x" : "y";
  const across = face === "up" ? "y" : "x";
  const outward = face === "right" ? 1 : -1;
  const result: ProgressionEdge[] = [];
  for (const [index, edge] of inputs.entries()) {
    const targetOffset = (index - (inputs.length - 1) / 2) * accessPortSpacing;
    const [end] = port(target, face, targetOffset);
    const source = boxes.get(edge.source)!;
    const [start] = port(source, exit);
    const order = start[axis] < end[axis] ? index : inputs.length - 1 - index;
    const channel = end[across] + outward * (extra + arrowApproach + order * lanePitch);
    const reach = (axis === "x" ? source.width : source.height) / 2 - 10;
    if (Math.abs(start[axis] - end[axis]) <= Math.min(lanePitch, reach))
      start[axis] = end[axis];
    const route = [start];
    if (start[axis] !== end[axis]) {
      if (outward * (start[across] - channel) < 10) return;
      route.push({ ...start, [across]: channel }, { ...end, [across]: channel });
    }
    if (outward * (start[across] - end[across]) < arrowApproach) return;
    route.push(end);
    result.push({
      ...edge,
      sourceHandle: exit,
      targetHandle: face,
      data: { route, targetOffset },
    });
  }
  return result;
}

function routeEdges(
  edges: ProgressionEdge[],
  boxes: Map<string, Box>,
  previous: Map<string, ProgressionEdge>,
  groups: Set<string>,
  repair = false,
) {
  const accessOffsets = new Map<string, number>();
  const fans = accessFans(edges.filter(({ arrow }) => arrow));
  for (const inputs of fans.values()) {
    const center = (id: string) => {
      const box = boxes.get(id)!;
      return box.x + box.width / 2;
    };
    inputs.sort((a, b) => center(a.source) - center(b.source));
    for (const [index, input] of inputs.entries())
      accessOffsets.set(
        input.id,
        (index - (inputs.length - 1) / 2) * accessPortSpacing,
      );
  }
  const routes = new Map<string, ProgressionEdge>();
  const painted: PaintedRoute[] = [];
  const paintedRoute = (edge: ProgressionEdge, route: GraphPoint[]): PaintedRoute => ({
    source: edge.fromRow ?? edge.source,
    alternative: edge.alternative,
    access: edge.access,
    segments: segments(route),
  });
  const accept = (
    edge: ProgressionEdge,
    route: GraphPoint[],
    targetOffset?: number,
  ) => {
    routes.set(edge.id, { ...edge, data: { route, targetOffset } });
    painted.push(paintedRoute(edge, route));
  };
  const approaches = new Map<string, Map<Side, Box>>();
  for (const edge of edges) {
    if (!edge.arrow) continue;
    const target = boxes.get(edge.target)!;
    const side =
      previous.get(edge.id)?.targetHandle ??
      edgeSides(boxes.get(edge.source)!, target).primary[1];
    const sides = approaches.get(edge.target) ?? new Map<Side, Box>();
    if (!sides.has(side)) sides.set(side, arrowheadBox(port(target, side)[0], side));
    approaches.set(edge.target, sides);
  }
  const obstaclesFor = ({ source, target }: ProgressionEdge) =>
    [...boxes].flatMap(([id, box]) => (id === source || id === target ? [] : [box]));
  const arrowheadsFor = ({ source, target }: ProgressionEdge) =>
    [...approaches].flatMap(([id, sides]) =>
      id === source || id === target ? [] : [...sides.values()],
    );
  if (!repair) {
    for (const inputs of fans.values()) {
      if (inputs.length < denseInputCount || inputs.some((e) => e.fromRow)) continue;
      const ordered = orderedInputs(inputs, boxes, "up");
      if (
        !ordered ||
        ordered.some((e) => obstaclesFor(e).some((b) => hitsBox(e.data!.route!, b)))
      )
        continue;
      for (const edge of ordered)
        accept(edge, edge.data!.route!, edge.data!.targetOffset);
    }
  }
  for (const edge of edges) {
    if (routes.has(edge.id)) continue;
    const old = previous.get(edge.id);
    const route = edge.fromRow || old?.fromRow ? undefined : old?.data?.route;
    const approach =
      route && route.length >= 2
        ? Math.hypot(
            route[route.length - 1].x - route[route.length - 2].x,
            route[route.length - 1].y - route[route.length - 2].y,
          )
        : 0;
    if (
      old &&
      route &&
      (!accessOffsets.has(edge.id) ||
        (accessOffsets.get(edge.id) === old.data?.targetOffset &&
          approach >= arrowApproach)) &&
      ![...obstaclesFor(edge), ...arrowheadsFor(edge)].some((box) =>
        hitsBox(route, box),
      )
    ) {
      accept(
        { ...edge, sourceHandle: old.sourceHandle, targetHandle: old.targetHandle },
        route,
        old.data?.targetOffset,
      );
    }
  }

  const incoming = new Map<string, ProgressionEdge[]>();
  for (const edge of edges) {
    if (!groups.has(edge.target)) continue;
    const inputs = incoming.get(edge.target) ?? [];
    inputs.push(edge);
    incoming.set(edge.target, inputs);
  }
  const offsets = joinPortOffsets(incoming, boxes);

  const path = (edge: ProgressionEdge, offset: number, pending?: PaintedRoute) =>
    chooseRoute(
      edge,
      boxes.get(edge.source)!,
      boxes.get(edge.target)!,
      obstaclesFor(edge),
      arrowheadsFor(edge),
      pending ? [...painted, pending] : painted,
      offset,
      accessOffsets.has(edge.id),
      repair,
    );
  const finish = (edge: ProgressionEdge, route?: RoutedEdge) => {
    if (route) {
      accept(
        { ...edge, sourceHandle: route.sourceHandle, targetHandle: route.targetHandle },
        route.points,
        route.targetOffset,
      );
    } else {
      routes.set(edge.id, edge);
    }
  };

  // Establish the marked endpoints before routing the feeders between them.
  const ordered = [
    ...edges.filter(({ arrow }) => arrow),
    ...edges.filter(({ arrow }) => !arrow),
  ];
  for (const edge of ordered) {
    if (routes.has(edge.id)) continue;
    const inputs = incoming.get(edge.target);
    const peer = inputs?.length === 2 && inputs.find(({ id }) => id !== edge.id);
    const accessOffset = accessOffsets.get(edge.id);
    const offset = accessOffset ?? offsets.get(edge.id) ?? 0;
    if (!peer || routes.has(peer.id)) {
      // A retained peer may have swapped ports during its original layout.
      const oldOffset =
        accessOffset == null ? previous.get(edge.id)?.data?.targetOffset : undefined;
      finish(edge, path(edge, oldOffset ?? offset));
      continue;
    }

    // An obstacle can send the geometrically right-hand input around the left.
    // Score both entry orders so the two paths do not appear to merge outside the join.
    const otherOffset = offsets.get(peer.id) ?? 0;
    const first = path(edge, offset);
    const second = path(peer, otherOffset, first && paintedRoute(edge, first.points));
    const swappedFirst = path(edge, otherOffset);
    const swappedSecond = path(
      peer,
      offset,
      swappedFirst && paintedRoute(edge, swappedFirst.points),
    );
    const total = (a?: RoutedEdge, b?: RoutedEdge) =>
      (a?.cost ?? Infinity) + (b?.cost ?? Infinity);
    if (total(swappedFirst, swappedSecond) + 8 < total(first, second)) {
      finish(edge, swappedFirst);
      finish(peer, swappedSecond);
    } else {
      finish(edge, first);
      finish(peer, second);
    }
  }
  return edges.map(({ id }) => routes.get(id)!);
}

export function arrowheadBox(point: GraphPoint, side: Side): Box {
  const depth = edgeStyle.arrowGap + edgeStyle.strokeWidth + edgeStyle.arrowLength;
  const radius = edgeStyle.arrowHalfWidth;
  const [, back] = port({ ...point, width: 0, height: 0 }, side, 0, depth);
  // Include the arrowhead and the gap to its card. Normal obstacle padding
  // also leaves room between the marker and a passing line.
  return point.x === back.x
    ? {
        x: point.x - radius,
        y: Math.min(point.y, back.y),
        width: 2 * radius,
        height: depth,
      }
    : {
        x: Math.min(point.x, back.x),
        y: point.y - radius,
        width: depth,
        height: 2 * radius,
      };
}

function edgeSides(source: Box, target: Box) {
  const down = target.y >= source.y;
  const right = target.x >= source.x;
  const vertical: [Side, Side] = down ? ["down", "up"] : ["up", "down"];
  const horizontal: [Side, Side] = right ? ["right", "left"] : ["left", "right"];
  const primary =
    target.y >= source.y + source.height + 12 ||
    source.y >= target.y + target.height + 12
      ? vertical
      : horizontal;
  return { down, vertical, horizontal, primary };
}

function chooseRoute(
  edge: ProgressionEdge,
  source: Box,
  target: Box,
  obstacles: Box[],
  arrowheads: Box[],
  painted: PaintedRoute[],
  offset: number,
  accessPort: boolean,
  repair: boolean,
) {
  const { down, vertical, horizontal, primary } = edgeSides(source, target);
  let pairs: [Side, Side][] = [
    primary,
    [vertical[0], horizontal[1]],
    [horizontal[0], vertical[1]],
    primary === vertical ? horizontal : vertical,
  ];
  if (edge.fromRow)
    pairs = (["down", "up"] as const).flatMap((start) =>
      (["up", "down", "right", "left"] as const).map(
        (end) => [start, end] as [Side, Side],
      ),
    );
  const fromOffset = edge.fromPort == null ? 0 : edge.fromPort - source.width / 2;
  let best: RoutedEdge | undefined;
  let fallback: RoutedEdge | undefined;
  for (const [sourceHandle, targetHandle] of pairs) {
    const [start, from] = port(source, sourceHandle, fromOffset);
    // Keep collector inputs close together on side approaches.
    const portOffset =
      !edge.arrow && (targetHandle === "left" || targetHandle === "right")
        ? offset / 2
        : offset;
    const [end, to] = port(
      target,
      targetHandle,
      portOffset,
      accessPort ? arrowApproach : undefined,
    );
    // Ordered inputs reserve room on the main face. When a detour tries
    // a shorter side the same fan offset can fall beyond the corner.
    if (!onFace(end, target, targetHandle)) continue;
    // Text measurement can put otherwise aligned card centers half a pixel apart.
    if (
      !edge.fromRow &&
      edge.arrow &&
      sourceHandle === vertical[0] &&
      targetHandle === vertical[1] &&
      Math.abs(start.x - end.x) <= 1
    ) {
      start.x = end.x;
      from.x = end.x;
    } else if (
      !edge.fromRow &&
      edge.arrow &&
      sourceHandle === horizontal[0] &&
      targetHandle === horizontal[1] &&
      Math.abs(start.y - end.y) <= 1
    ) {
      start.y = end.y;
      from.y = end.y;
    }
    const [, landing] = edge.arrow
      ? port(target, targetHandle, offset, arrowApproach)
      : [end, to];
    const midY = (from.y + to.y) / 2;
    const preferredY =
      from.y + Math.sign(to.y - from.y) * Math.min(13, Math.abs(midY - from.y));
    const xs = new Set([
      (from.x + to.x) / 2,
      to.x,
      from.x,
      landing.x,
      ...obstacles.flatMap((box) => [box.x - 16, box.x + box.width + 16]),
    ]);
    const ys = new Set([
      preferredY,
      midY,
      from.y,
      to.y,
      landing.y,
      ...obstacles.flatMap((box) => [box.y - 16, box.y + box.height + 16]),
    ]);
    // Search extra channels only on repair. The usual handful of midpoint
    // tracks is insufficient for a dense fan, even if every card fits.
    if (
      repair &&
      primary === vertical &&
      sourceHandle === vertical[0] &&
      targetHandle === vertical[1]
    ) {
      const sign = down ? 1 : -1;
      const span = (landing.y - from.y) * sign;
      const steps = Math.min(24, Math.floor(span / 3));
      for (let i = 1; i < steps; ++i) ys.add(from.y + (sign * i * span) / steps);
    }
    const paths = [
      ...[...ys].map((y) => [
        { x: from.x, y },
        { x: to.x, y },
      ]),
      ...[...xs].map((x) => [
        { x, y: from.y },
        { x, y: to.y },
      ]),
    ];
    if (sourceHandle === vertical[0] && targetHandle === vertical[1]) {
      const leave = from.y + (down ? 10 : -10);
      const arrive = to.y + (down ? -10 : 10);
      for (const x of xs) {
        paths.push([
          { x: from.x, y: leave },
          { x, y: leave },
          { x, y: arrive },
          { x: to.x, y: arrive },
        ]);
      }
    }
    for (const through of paths) {
      const middle = [from, ...through, to];
      if (hitsBox(middle, source, 0) || hitsBox(middle, target, 0)) continue;
      const points = compactPoints([start, ...middle, end]);
      if (!cleanTurns(points)) continue;
      const blocked = obstacles.filter((box) => hitsBox(points, box)).length;
      if (blocked && best) continue;
      const routeSegments = segments(points);
      const approach = routeSegments[routeSegments.length - 1];
      // The rounded corner and X6's marker inset both shorten the final shaft.
      const shortfall = edge.arrow
        ? Math.max(0, arrowApproach - (approach.end - approach.start))
        : 0;
      const cost =
        blocked * 100_000 +
        shortfall * 24 +
        arrowheads.filter((box) => hitsBox(points, box)).length * 500 +
        routeInterference(
          edge.fromRow ? { ...edge, source: edge.fromRow } : edge,
          routeSegments,
          painted,
        ) +
        points
          .slice(1)
          .reduce(
            (distance, point, index) =>
              distance +
              Math.abs(point.x - points[index].x) +
              Math.abs(point.y - points[index].y),
            0,
          ) +
        (points.length - 2) * 18 +
        (sourceHandle === primary[0] ? 0 : 140) +
        (targetHandle === primary[1] ? 0 : 180);
      const route = { sourceHandle, targetHandle, points, targetOffset: offset, cost };
      if (blocked) {
        if (!fallback || cost < fallback.cost) fallback = route;
      } else if (!best || cost < best.cost) {
        best = route;
      }
    }
  }
  return best ?? fallback;
}

export function onFace(point: GraphPoint, box: Box, side: Side) {
  if (side === "up" || side === "down")
    return (
      point.y === (side === "up" ? box.y : box.y + box.height) &&
      point.x >= box.x &&
      point.x <= box.x + box.width
    );
  return (
    point.x === (side === "left" ? box.x : box.x + box.width) &&
    point.y >= box.y &&
    point.y <= box.y + box.height
  );
}

function cleanTurns(points: GraphPoint[]) {
  return points.slice(2).every((point, index) => {
    const a = points[index];
    const b = points[index + 1];
    return (b.x - a.x) * (point.x - b.x) + (b.y - a.y) * (point.y - b.y) >= 0;
  });
}

type Segment = { vertical: boolean; lane: number; start: number; end: number };
type PaintedRoute = Pick<ProgressionEdge, "source" | "alternative" | "access"> & {
  segments: Segment[];
};

function segments(points: GraphPoint[]): Segment[] {
  return points.slice(1).map((point, index) => {
    const prev = points[index];
    const vertical = point.x === prev.x;
    const a = vertical ? point.y : point.x;
    const b = vertical ? prev.y : prev.x;
    return {
      vertical,
      lane: vertical ? point.x : point.y,
      start: Math.min(a, b),
      end: Math.max(a, b),
    };
  });
}

function routeInterference(
  edge: ProgressionEdge,
  candidate: Segment[],
  painted: PaintedRoute[],
) {
  let cost = 0;
  for (const other of painted) {
    for (const [i, a] of candidate.entries()) {
      for (const [j, b] of other.segments.entries()) {
        if (a.vertical === b.vertical) {
          const separation = Math.abs(a.lane - b.lane);
          if (separation >= 7) continue;
          const overlap = Math.min(a.end, b.end) - Math.max(a.start, b.start);
          if (overlap <= 0) continue;
          // A long access connection can otherwise score well by painting
          // over an unrelated requirement. Preserve the independent tracks.
          if (
            edge.source !== other.source &&
            separation < edgeStyle.strokeWidth &&
            overlap > edgeStyle.strokeWidth
          ) {
            cost += 10_000;
          }
          const sharedTrunk =
            edge.source === other.source &&
            edge.alternative === other.alternative &&
            i < 2 &&
            j < 2 &&
            a.lane === b.lane;
          if (!sharedTrunk) cost += 42 + overlap * 0.8;
        } else if (
          a.start < b.lane &&
          b.lane < a.end &&
          b.start < a.lane &&
          a.lane < b.end
        ) {
          cost += 52;
        } else if (
          edge.source !== other.source &&
          a.start - 2 <= b.lane &&
          b.lane <= a.end + 2 &&
          b.start - 2 <= a.lane &&
          a.lane <= b.end + 2
        ) {
          cost += 32;
        }
      }
    }
  }
  return cost;
}

export function compactPoints(points: GraphPoint[]) {
  const result: GraphPoint[] = [];
  for (const point of points) {
    const last = result[result.length - 1];
    if (last?.x === point.x && last.y === point.y) continue;
    const before = result[result.length - 2];
    if (
      last &&
      before &&
      ((before.x === last.x &&
        last.x === point.x &&
        (last.y - before.y) * (point.y - last.y) >= 0) ||
        (before.y === last.y &&
          last.y === point.y &&
          (last.x - before.x) * (point.x - last.x) >= 0))
    )
      result.pop();
    result.push(point);
  }
  return result;
}
