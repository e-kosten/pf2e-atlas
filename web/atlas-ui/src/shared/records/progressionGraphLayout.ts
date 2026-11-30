import {
  isJoin,
  type GraphItem,
  type GraphContents,
  type GraphRelation,
} from "./progressionGraphModel";

export type GraphPoint = { x: number; y: number };
export type ProgressionNode = {
  id: string;
  data: GraphItem;
  position: GraphPoint;
  size: CardSize;
  ariaLabel: string;
};
export type ProgressionEdge = GraphRelation & {
  ariaLabel: string;
  arrow: boolean;
  sourceHandle?: Side;
  targetHandle?: Side;
  data?: { route?: GraphPoint[]; targetOffset?: number };
};
export type GraphLayout = { nodes: ProgressionNode[]; edges: ProgressionEdge[] };
export type LayoutIntent = "expand" | "compact";

export type CardSize = { width: number; height: number };
type Box = GraphPoint & CardSize;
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
const clearance = 10;
const edgeClearance = 6;
const localShifts = [0, -56, 56, -112, 112];
const minimumReflowGain = 96;

export async function layoutProgression(
  graph: GraphContents,
  sizes: ReadonlyMap<string, CardSize>,
  previous?: GraphLayout,
  anchor?: string,
  intent: LayoutIntent = "expand",
): Promise<GraphLayout> {
  let boxes = new Map(
    previous?.nodes
      .filter(({ id }) => graph.items.has(id))
      .map((node) => [node.id, { ...node.position, ...node.size }]),
  );
  // Resize around the card center. Move only colliding cards, keeping the
  // expansion anchor's center fixed whenever its metadata changes.
  for (const [id, box] of [...boxes].sort(
    ([a], [b]) => Number(b === anchor) - Number(a === anchor),
  )) {
    const size = sizes.get(id)!;
    const current = boxes.get(id)!;
    if (size.width === box.width && size.height === box.height) continue;
    const resized = {
      x: current.x + (box.width - size.width) / 2,
      y: current.y + (box.height - size.height) / 2,
      ...size,
    };
    boxes.delete(id);
    if (id === anchor) {
      for (const [otherId, moved] of placeObstructions(boxes, [resized], Infinity)!)
        boxes.set(otherId, moved);
      boxes.set(id, resized);
    } else {
      const replacements = [[id, resized]] as const;
      if (!fitNearby(boxes, replacements, anchor)) placeOutward(boxes, replacements);
    }
  }
  const added = [...graph.items.keys()].filter((id) => !boxes.has(id));
  if (added.length) {
    const subset = new Set(anchor ? [anchor, ...added] : added);
    const proposed = await preferredPositions(graph, sizes, subset);
    const pinned = anchor ? boxes.get(anchor) : undefined;
    if (pinned && anchor) {
      alignPositions(proposed, anchor, pinned);
      const inPlace = added.map((id) => [id, proposed.get(id)!] as const);
      if (!fitNearby(boxes, inPlace, anchor)) {
        const outward = new Map(boxes);
        placeOutward(outward, inPlace);
        boxes =
          intent === "expand"
            ? await reflowExpansion(graph, sizes, boxes, outward, anchor, inPlace)
            : outward;
      }
    } else {
      for (const id of added) boxes.set(id, proposed.get(id)!);
    }
  }
  if (intent === "compact" && anchor && boxes.has(anchor)) {
    boxes = await compactSurvivors(graph, sizes, boxes, anchor);
  }

  const nodes = [...graph.items].map(([id, data]): ProgressionNode => {
    const { x, y, width, height } = boxes.get(id)!;
    return {
      id,
      data,
      position: { x, y },
      size: { width, height },
      ariaLabel: data.level != null ? `${data.label}, Level ${data.level}` : data.label,
    };
  });
  const edges = [...graph.relations.values()].map((relation): ProgressionEdge => {
    const source = graph.items.get(relation.source)!;
    const target = graph.items.get(relation.target)!;
    return {
      ...relation,
      data: {},
      ariaLabel: relation.alternative
        ? `${source.label} is an alternative for ${target.label}`
        : `${source.label} is required by ${target.label}`,
      arrow: !isJoin(target),
    };
  });
  const previousNodes = new Map(
    previous?.nodes.map((node) => [node.id, { ...node.position, ...node.size }]),
  );
  const oldEdges = new Map(
    previous?.edges
      .filter(({ source, target }) =>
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

function fitNearby(
  boxes: Map<string, Box>,
  added: readonly (readonly [string, Box])[],
  anchor?: string,
) {
  const occupied = [...boxes.values()];
  const open = localShifts.find((offset) =>
    added.every(([, box]) =>
      occupied.every((obstacle) => !overlaps({ ...box, x: box.x + offset }, obstacle)),
    ),
  );
  if (open !== undefined) {
    for (const [id, box] of added) boxes.set(id, { ...box, x: box.x + open });
    return true;
  }

  const reflow = placeObstructions(
    boxes,
    added.map(([, box]) => box),
    212,
    anchor,
  );
  if (reflow) {
    for (const [id, box] of reflow) boxes.set(id, box);
    for (const [id, box] of added) boxes.set(id, box);
    return true;
  }
  return false;
}

function placeOutward(
  boxes: Map<string, Box>,
  added: readonly (readonly [string, Box])[],
) {
  const occupied = [...boxes.values()];
  const right =
    Math.max(...occupied.map((box) => box.x + box.width)) +
    32 -
    Math.min(...added.map(([, box]) => box.x));
  const left =
    Math.min(...occupied.map((box) => box.x)) -
    32 -
    Math.max(...added.map(([, box]) => box.x + box.width));
  const offset = Math.abs(left) < right ? left : right;
  for (const [id, box] of added) boxes.set(id, { ...box, x: box.x + offset });
}

async function reflowExpansion(
  graph: GraphContents,
  sizes: ReadonlyMap<string, CardSize>,
  previous: Map<string, Box>,
  outward: Map<string, Box>,
  anchor: string,
  added: readonly (readonly [string, Box])[],
) {
  const adjacent = cardNeighbors(graph);
  const newBranch = new Set([anchor, ...added.map(([id]) => id)]);
  const neighborhood = new Set(newBranch);
  for (const [id, box] of previous) {
    if (!added.some(([, addition]) => overlaps(box, addition))) continue;
    neighborhood.add(id);
    for (const neighbor of adjacent.get(id) ?? []) neighborhood.add(neighbor);
  }

  const startSpread = extent(outward, newBranch);
  const startEnvelope = extent(outward, outward.keys());
  function improves(candidate: Map<string, Box>) {
    const gain = spreadGain(startSpread, extent(candidate, newBranch));
    const envelope = extent(candidate, candidate.keys());
    return (
      gain >= minimumReflowGain &&
      envelope.width <= startEnvelope.width + gain / 2 &&
      envelope.height <= startEnvelope.height + gain / 2
    );
  }

  const local = await anchoredReflow(graph, sizes, outward, anchor, neighborhood);
  if (local && improves(local)) {
    bringLeafBranchesCloser(graph, local, anchor, neighborhood);
    return local;
  }

  const component = connectedCards(adjacent, anchor);
  if ([...newBranch].some((id) => !component.has(id))) return outward;
  if (
    component.size === neighborhood.size &&
    [...component].every((id) => neighborhood.has(id))
  )
    return outward;
  const wider = await anchoredReflow(graph, sizes, outward, anchor, component);
  if (!wider || !improves(wider)) return outward;
  bringLeafBranchesCloser(graph, wider, anchor, component);
  return wider;
}

async function compactSurvivors(
  graph: GraphContents,
  sizes: ReadonlyMap<string, CardSize>,
  previous: Map<string, Box>,
  anchor: string,
) {
  const component = connectedCards(cardNeighbors(graph), anchor);
  if (component.size < 2) return previous;
  const compact = await anchoredReflow(graph, sizes, previous, anchor, component);
  if (!compact) return previous;
  bringLeafBranchesCloser(graph, compact, anchor, component);

  const before = extent(previous, component);
  const after = extent(compact, component);
  if (spreadGain(before, after) >= minimumReflowGain) return compact;
  if (
    after.width > before.width + minimumReflowGain / 2 ||
    after.height > before.height + minimumReflowGain / 2
  )
    return previous;

  // A shorter run between related cards can be useful even when the outer
  // cards already fit. Compare per link so a busy graph needs a real gain.
  let links = 0;
  let saved = 0;
  for (const { source, target } of graph.relations.values()) {
    if (!component.has(source) || !component.has(target)) continue;
    links += 1;
    saved +=
      distance(previous.get(source)!, previous.get(target)!) -
      distance(compact.get(source)!, compact.get(target)!);
  }
  return links && saved / links >= minimumReflowGain / 2 ? compact : previous;
}

async function anchoredReflow(
  graph: GraphContents,
  sizes: ReadonlyMap<string, CardSize>,
  baseline: Map<string, Box>,
  anchor: string,
  ids: Set<string>,
) {
  // The existing placement remains usable if the optional layout fails.
  const candidate = await preferredPositions(graph, sizes, ids).catch(() => undefined);
  if (!candidate || candidate.size !== ids.size || !candidate.has(anchor)) return;
  alignPositions(candidate, anchor, baseline.get(anchor)!);
  const occupied = [...baseline].flatMap(([id, box]) => (ids.has(id) ? [] : [box]));
  for (const box of candidate.values()) {
    if (occupied.some((other) => overlaps(box, other))) return;
    occupied.push(box);
  }
  return new Map([...baseline, ...candidate]);
}

function bringLeafBranchesCloser(
  graph: GraphContents,
  boxes: Map<string, Box>,
  anchor: string,
  movable: Set<string>,
) {
  const neighbors = cardNeighbors(graph);
  const relations = [...graph.relations.values()];
  for (const [join, item] of graph.items) {
    if (!isJoin(item) || !movable.has(join)) continue;
    const children = relations.filter(({ source }) => source === join);
    if (children.length !== 1) continue;
    const child = children[0].target;
    if (!graph.items.get(child)?.navigation || neighbors.get(child)?.size !== 1)
      continue;

    const parents = relations
      .filter(({ target }) => target === join)
      .map(({ source }) => source);
    const records = parents.filter((id) => graph.items.get(id)?.navigation);
    const context = parents.filter((id) => !graph.items.get(id)?.navigation);
    if (
      records.length !== 1 ||
      !context.length ||
      context.some((id) => neighbors.get(id)?.size !== 1)
    )
      continue;

    // A join with one record input can be placed beside that record when its
    // other inputs and its output have no connections outside the group.
    const group = new Set([join, child, ...context]);
    if (group.has(anchor) || [...group].some((id) => !movable.has(id))) continue;
    const parent = boxes.get(records[0])!;
    const junction = boxes.get(join)!;
    const targetX = parent.x + (parent.width - junction.width) / 2;
    if (
      junction.y < parent.y + parent.height + clearance ||
      Math.abs(targetX - junction.x) < 3 * minimumReflowGain
    )
      continue;

    const fixed = [...boxes].flatMap(([id, box]) => (group.has(id) ? [] : [box]));
    const branch = [...group].map((id) => [id, boxes.get(id)!] as const);
    const left = Math.min(...[...boxes.values()].map((box) => box.x));
    const right = Math.max(...[...boxes.values()].map((box) => box.x + box.width));
    let best = distance(parent, junction) - minimumReflowGain;
    let position: { x: number; y: number } | undefined;
    const row = parent.height + clearance;
    for (const y of [0, Math.round(row / 2), row]) {
      const shifts = new Set([targetX - junction.x]);
      for (const [, box] of branch) {
        for (const block of fixed) {
          if (
            box.y + y >= block.y + block.height + clearance ||
            block.y >= box.y + y + box.height + clearance
          )
            continue;
          shifts.add(block.x - box.x - box.width - clearance);
          shifts.add(block.x + block.width + clearance - box.x);
        }
      }
      for (const x of shifts) {
        const score = distance(parent, {
          ...junction,
          x: junction.x + x,
          y: junction.y + y,
        });
        if (score >= best) continue;
        if (
          branch.some(
            ([, box]) =>
              box.x + x < left ||
              box.x + x + box.width > right ||
              fixed.some((block) =>
                overlaps({ ...box, x: box.x + x, y: box.y + y }, block),
              ),
          )
        )
          continue;
        best = score;
        position = { x, y };
      }
    }
    if (position) {
      for (const [id, box] of branch)
        boxes.set(id, { ...box, x: box.x + position.x, y: box.y + position.y });
    }
  }
}

function alignPositions(positions: Map<string, Box>, anchor: string, pinned: Box) {
  const from = positions.get(anchor)!;
  const x = pinned.x + (pinned.width - from.width) / 2 - from.x;
  const y = pinned.y + (pinned.height - from.height) / 2 - from.y;
  for (const [id, box] of positions)
    positions.set(id, { ...box, x: box.x + x, y: box.y + y });
}

function cardNeighbors(graph: GraphContents) {
  const adjacent = new Map(
    [...graph.items.keys()].map((id) => [id, new Set<string>()]),
  );
  for (const { source, target } of graph.relations.values()) {
    adjacent.get(source)!.add(target);
    adjacent.get(target)!.add(source);
  }
  return adjacent;
}

function connectedCards(adjacent: Map<string, Set<string>>, anchor: string) {
  const component = new Set([anchor]);
  for (const id of component)
    for (const neighbor of adjacent.get(id) ?? []) component.add(neighbor);
  return component;
}

function extent(boxes: Map<string, Box>, ids: Iterable<string>) {
  const bounds = [...ids].map((id) => boxes.get(id)!);
  return {
    width:
      Math.max(...bounds.map((box) => box.x + box.width)) -
      Math.min(...bounds.map((box) => box.x)),
    height:
      Math.max(...bounds.map((box) => box.y + box.height)) -
      Math.min(...bounds.map((box) => box.y)),
  };
}

function spreadGain(before: CardSize, after: CardSize) {
  const width = before.width - after.width;
  const height = before.height - after.height;
  const gain = Math.max(width, height);
  // A gain on one axis should not simply move the empty space to the other.
  return Math.min(width, height) >= -gain / 2 ? gain : 0;
}

function distance(a: Box, b: Box) {
  return (
    Math.abs(a.x + a.width / 2 - b.x - b.width / 2) +
    Math.abs(a.y + a.height / 2 - b.y - b.height / 2)
  );
}

function placeObstructions(
  boxes: Map<string, Box>,
  added: Box[],
  distance: number,
  anchor?: string,
) {
  const affected = [...boxes].filter(([, box]) =>
    added.some((next) => overlaps(box, next)),
  );
  if (
    Number.isFinite(distance) &&
    (affected.length > 4 || affected.some(([id]) => id === anchor))
  )
    return;
  const moving = new Set(affected.map(([id]) => id));
  const occupied = [
    ...added,
    ...[...boxes].flatMap(([id, box]) => (moving.has(id) ? [] : [box])),
  ];
  const positioned = new Map<string, Box>();
  for (const [id, box] of affected) {
    const slots = occupied
      .filter(
        (other) =>
          other.y < box.y + box.height + clearance &&
          other.y + other.height + clearance > box.y,
      )
      .flatMap((other) => [other.x - box.width - 22, other.x + other.width + 22])
      .filter((x) => Math.abs(x - box.x) <= distance)
      .sort((left, right) => Math.abs(left - box.x) - Math.abs(right - box.x));
    const x = slots.find((candidate) =>
      occupied.every((spot) => !overlaps({ ...box, x: candidate }, spot)),
    );
    if (x === undefined) return;
    const placed = { ...box, x };
    positioned.set(id, placed);
    occupied.push(placed);
  }
  return positioned;
}

async function preferredPositions(
  graph: GraphContents,
  sizes: ReadonlyMap<string, CardSize>,
  ids: Set<string>,
) {
  const { default: ELK } = await import("elkjs/lib/elk.bundled.js");
  const elk = new ELK();
  const { children } = await elk.layout({
    id: "progression",
    layoutOptions: {
      "elk.algorithm": "layered",
      "elk.direction": "DOWN",
      "elk.spacing.nodeNode": "28",
      "elk.layered.spacing.nodeNodeBetweenLayers": "36",
    },
    children: [...ids].map((id) => ({
      id,
      ...sizes.get(id)!,
    })),
    edges: [...graph.relations.values()].flatMap(({ id, source, target }) =>
      ids.has(source) && ids.has(target)
        ? [{ id, sources: [source], targets: [target] }]
        : [],
    ),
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

function overlaps(a: Box, b: Box) {
  return (
    a.x < b.x + b.width + clearance &&
    a.x + a.width + clearance > b.x &&
    a.y < b.y + b.height + clearance &&
    a.y + a.height + clearance > b.y
  );
}

function hitsBox(points: GraphPoint[], box: Box, padding = edgeClearance) {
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

function port(box: Box, side: Side, offset = 0, stub = 10): [GraphPoint, GraphPoint] {
  const x =
    box.x +
    (side === "left" ? 0 : side === "right" ? box.width : box.width / 2 + offset);
  const y =
    box.y +
    (side === "up" ? 0 : side === "down" ? box.height : box.height / 2 + offset / 2);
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
  const reach = 13;
  for (const [target, edges] of incoming) {
    if (edges.length < 2) continue;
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

function routeEdges(
  edges: ProgressionEdge[],
  boxes: Map<string, Box>,
  previous: Map<string, ProgressionEdge>,
  groups: Set<string>,
) {
  const routes = new Map<string, ProgressionEdge>();
  const painted: PaintedRoute[] = [];
  const paintedRoute = (edge: ProgressionEdge, route: GraphPoint[]): PaintedRoute => ({
    source: edge.source,
    alternative: edge.alternative,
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
    if (!sides.has(side)) sides.set(side, arrowheadBox(target, side));
    approaches.set(edge.target, sides);
  }
  const obstaclesFor = ({ source, target }: ProgressionEdge) =>
    [...boxes].flatMap(([id, box]) => (id === source || id === target ? [] : [box]));
  const arrowheadsFor = ({ source, target }: ProgressionEdge) =>
    [...approaches].flatMap(([id, sides]) =>
      id === source || id === target ? [] : [...sides.values()],
    );
  for (const edge of edges) {
    const old = previous.get(edge.id);
    const route = old?.data?.route;
    if (
      old &&
      route &&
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
    const offset = offsets.get(edge.id) ?? 0;
    if (!peer || routes.has(peer.id)) {
      // A retained peer may have swapped ports during its original layout.
      const oldOffset = previous.get(edge.id)?.data?.targetOffset;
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

function arrowheadBox(target: Box, side: Side): Box {
  const depth = edgeStyle.arrowGap + edgeStyle.strokeWidth + edgeStyle.arrowLength;
  const radius = edgeStyle.arrowHalfWidth;
  const [point, back] = port(target, side, 0, depth);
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
) {
  const { down, vertical, horizontal, primary } = edgeSides(source, target);
  const pairs: [Side, Side][] = [
    primary,
    [vertical[0], horizontal[1]],
    [horizontal[0], vertical[1]],
    primary === vertical ? horizontal : vertical,
  ];
  let best: RoutedEdge | undefined;
  let fallback: RoutedEdge | undefined;
  for (const [sourceHandle, targetHandle] of pairs) {
    const [start, from] = port(source, sourceHandle);
    const [end, to] = port(target, targetHandle, offset);
    // Text measurement can put otherwise aligned card centers half a pixel apart.
    if (
      edge.arrow &&
      sourceHandle === vertical[0] &&
      targetHandle === vertical[1] &&
      Math.abs(start.x - end.x) <= 1
    ) {
      start.x = end.x;
      from.x = end.x;
    } else if (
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
        routeInterference(edge, routeSegments, painted) +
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

function cleanTurns(points: GraphPoint[]) {
  return points.slice(2).every((point, index) => {
    const a = points[index];
    const b = points[index + 1];
    return (b.x - a.x) * (point.x - b.x) + (b.y - a.y) * (point.y - b.y) >= 0;
  });
}

type Segment = { vertical: boolean; lane: number; start: number; end: number };
type PaintedRoute = Pick<ProgressionEdge, "source" | "alternative"> & {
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
          if (Math.abs(a.lane - b.lane) >= 7) continue;
          const overlap = Math.min(a.end, b.end) - Math.max(a.start, b.start);
          if (overlap <= 0) continue;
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

function compactPoints(points: GraphPoint[]) {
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
