import { MarkerType, type Edge, type Node, type XYPosition } from "@xyflow/react";
import {
  canvasProgression,
  isJoin,
  type GraphItem,
  type GraphModel,
} from "./progressionGraphModel";

export type ProgressionNode = Node<GraphItem, "progression">;
export type ProgressionEdge = Edge<{ route?: XYPosition[]; targetOffset?: number }>;
export type GraphLayout = { nodes: ProgressionNode[]; edges: ProgressionEdge[] };

type Box = XYPosition & { width: number; height: number };
type Side = "up" | "down" | "left" | "right";
const clearance = 10;
const edgeClearance = 6;
const localShifts = [0, -56, 56, -112, 112];

function size(item: GraphItem) {
  return isJoin(item) ? { width: 58, height: 26 } : { width: 158, height: 58 };
}

export async function layoutProgression(
  sourceGraph: GraphModel,
  previous?: GraphLayout,
  anchor?: string,
): Promise<GraphLayout> {
  const graph = canvasProgression(sourceGraph);
  const boxes = new Map(
    previous?.nodes
      .filter(({ id }) => graph.items.has(id))
      .map((node) => [node.id, { ...node.position, ...size(node.data) }]),
  );
  const added = [...graph.items.keys()].filter((id) => !boxes.has(id));
  if (added.length) {
    const subset = new Set(anchor ? [anchor, ...added] : added);
    const proposed = await preferredPositions(graph, subset);
    const pinned = anchor && boxes.get(anchor);
    if (pinned && anchor) {
      const from = proposed.get(anchor)!;
      const inPlace = added.map((id) => {
        const geometry = proposed.get(id)!;
        return [
          id,
          {
            ...geometry,
            x: geometry.x - from.x + pinned.x,
            y: geometry.y - from.y + pinned.y,
          },
        ] as const;
      });
      fitExpansion(boxes, inPlace, anchor);
    } else {
      for (const id of added) boxes.set(id, proposed.get(id)!);
    }
  }

  const nodes = [...graph.items].map(([id, data]): ProgressionNode => {
    const { x, y, width, height } = boxes.get(id)!;
    return {
      id,
      type: "progression",
      data,
      position: { x, y },
      style: { width, height },
      ariaLabel: data.level != null ? `${data.label}, Level ${data.level}` : data.label,
    };
  });
  const edges = [...graph.relations.values()].map((relation): ProgressionEdge => {
    const source = graph.items.get(relation.source)!;
    const target = graph.items.get(relation.target)!;
    return {
      ...relation,
      data: {},
      className: relation.alternative ? "progression-graph__alternative" : undefined,
      ariaLabel: relation.alternative
        ? `${source.label} is an alternative for ${target.label}`
        : `${source.label} is required by ${target.label}`,
      markerEnd: isJoin(target)
        ? undefined
        : {
            type: MarkerType.Arrow,
            color: "var(--muted)",
            width: 15,
            height: 15,
          },
    };
  });
  const previousNodes = new Map(
    previous?.nodes.map((node) => [node.id, node.position]),
  );
  const oldEdges = new Map(
    previous?.edges
      .filter(({ source, target }) =>
        [source, target].every((id) => {
          const before = previousNodes.get(id);
          const after = boxes.get(id);
          return before && after && before.x === after.x && before.y === after.y;
        }),
      )
      .map((edge) => [edge.id, edge]),
  );
  const joins = new Set(nodes.filter(({ data }) => isJoin(data)).map(({ id }) => id));
  return { nodes, edges: routeEdges(edges, boxes, oldEdges, joins) };
}

function fitExpansion(
  boxes: Map<string, Box>,
  added: readonly (readonly [string, Box])[],
  anchor: string,
) {
  const occupied = [...boxes.values()];
  const open = localShifts.find((offset) =>
    added.every(([, box]) =>
      occupied.every((obstacle) => !overlaps({ ...box, x: box.x + offset }, obstacle)),
    ),
  );
  if (open !== undefined) {
    for (const [id, box] of added) boxes.set(id, { ...box, x: box.x + open });
    return;
  }

  const reflow = localReflow(
    boxes,
    added.map(([, box]) => box),
    anchor,
  );
  if (reflow) {
    for (const [id, box] of reflow) boxes.set(id, box);
    for (const [id, box] of added) boxes.set(id, box);
    return;
  }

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

function localReflow(boxes: Map<string, Box>, added: Box[], anchor: string) {
  const affected = [...boxes].filter(([, box]) =>
    added.some((next) => overlaps(box, next)),
  );
  if (affected.length > 4 || affected.some(([id]) => id === anchor)) return;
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
      .filter((x) => Math.abs(x - box.x) <= 212)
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
  graph: ReturnType<typeof canvasProgression>,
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
    children: [...ids].map((id) => ({ id, ...size(graph.items.get(id)!) })),
    edges: [...graph.relations.values()].flatMap(({ id, source, target }) =>
      ids.has(source) && ids.has(target)
        ? [{ id, sources: [source], targets: [target] }]
        : [],
    ),
  });
  return new Map(
    children?.map(({ id, x, y }) => [
      id,
      { x: Math.round(x ?? 0), y: Math.round(y ?? 0), ...size(graph.items.get(id)!) },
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

function hitsBox(points: XYPosition[], box: Box, padding = edgeClearance) {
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

function port(box: Box, side: Side, offset = 0): [XYPosition, XYPosition] {
  const x =
    box.x +
    (side === "left" ? 0 : side === "right" ? box.width : box.width / 2 + offset);
  const y =
    box.y +
    (side === "up" ? 0 : side === "down" ? box.height : box.height / 2 + offset / 2);
  const stub = 10;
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
  points: XYPosition[];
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
  const paintedRoute = (edge: ProgressionEdge, route: XYPosition[]): PaintedRoute => ({
    source: edge.source,
    className: edge.className,
    segments: segments(route),
  });
  const accept = (
    edge: ProgressionEdge,
    route: XYPosition[],
    targetOffset?: number,
  ) => {
    routes.set(edge.id, { ...edge, data: { route, targetOffset } });
    painted.push(paintedRoute(edge, route));
  };
  const obstaclesFor = ({ source, target }: ProgressionEdge) =>
    [...boxes].flatMap(([id, box]) => (id === source || id === target ? [] : [box]));
  for (const edge of edges) {
    const old = previous.get(edge.id);
    const route = old?.data?.route;
    if (old && route && !obstaclesFor(edge).some((box) => hitsBox(route, box))) {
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

  for (const edge of edges) {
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

function chooseRoute(
  edge: ProgressionEdge,
  source: Box,
  target: Box,
  obstacles: Box[],
  painted: PaintedRoute[],
  offset: number,
) {
  const down = target.y >= source.y;
  const right = target.x >= source.x;
  const vertical: [Side, Side] = down ? ["down", "up"] : ["up", "down"];
  const horizontal: [Side, Side] = right ? ["right", "left"] : ["left", "right"];
  const primary =
    target.y >= source.y + source.height + 12 ||
    source.y >= target.y + target.height + 12
      ? vertical
      : horizontal;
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
    const midY = (from.y + to.y) / 2;
    const preferredY =
      from.y + Math.sign(to.y - from.y) * Math.min(13, Math.abs(midY - from.y));
    const xs = new Set([
      (from.x + to.x) / 2,
      to.x,
      from.x,
      ...obstacles.flatMap((box) => [box.x - 16, box.x + box.width + 16]),
    ]);
    const ys = new Set([
      preferredY,
      midY,
      from.y,
      to.y,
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
      const cost =
        blocked * 100_000 +
        routeInterference(edge, segments(points), painted) +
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

function cleanTurns(points: XYPosition[]) {
  return points.slice(2).every((point, index) => {
    const a = points[index];
    const b = points[index + 1];
    return (b.x - a.x) * (point.x - b.x) + (b.y - a.y) * (point.y - b.y) >= 0;
  });
}

type Segment = { vertical: boolean; lane: number; start: number; end: number };
type PaintedRoute = Pick<ProgressionEdge, "source" | "className"> & {
  segments: Segment[];
};

function segments(points: XYPosition[]): Segment[] {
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
            edge.className === other.className &&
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

function compactPoints(points: XYPosition[]) {
  const result: XYPosition[] = [];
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
