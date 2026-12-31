import { Line, Point, Rectangle, type Path } from "@antv/x6/es/geometry/index.js";
import { rounded as roundedPreset } from "@antv/x6/es/registry/connector/rounded.js";
import {
  arrowheadBox,
  compactPoints,
  connectorTarget,
  edgeStyle,
  onFace,
  type Box,
  type GraphLayout,
  type GraphPoint,
  type ProgressionEdge,
} from "./progressionGraphLayout";

// X6's rounded preset is a pure path builder. Its registry type also
// describes connectors that require an EdgeView.
const rounded = roundedPreset as (
  source: GraphPoint,
  target: GraphPoint,
  vertices: GraphPoint[],
  options: { radius: number; raw: true },
) => Path;
const minimumPaintedApproach = 7;

export function connectorGeometry(edge: ProgressionEdge) {
  const route = edge.data?.route;
  if (!route || route.length < 2) return;
  return {
    source: route[0],
    target: connectorTarget(route, edge.arrow),
    vertices: route.slice(1, -1),
    router: "normal",
    connector: { name: "rounded", args: { radius: edgeStyle.cornerRadius } },
  };
}

function paintedPath(edge: ProgressionEdge) {
  const geometry = connectorGeometry(edge);
  if (!geometry) return;
  const { source, vertices, connector } = geometry;
  const target = Point.create(geometry.target);
  // X6 insets the path terminal by the marker stroke width when it paints.
  if (edge.arrow)
    target.move(vertices[vertices.length - 1] ?? source, -edgeStyle.strokeWidth);
  return rounded(source, target, vertices, { ...connector.args, raw: true });
}

function paintedLines(path: Path) {
  return (
    path
      .toPolylines({ precision: 2 })
      ?.flatMap(({ points }) =>
        points.slice(1).map((point, index) => new Line(points[index], point)),
      ) ?? []
  );
}

export function connectorMayCross(edge: ProgressionEdge, box: Box) {
  const path = paintedPath(edge);
  if (!path) return true;
  const lines = paintedLines(path);
  return !lines.length || intersects(lines, inflatedBox(box));
}

function inflatedBox({ x, y, width, height }: Box) {
  return new Rectangle(x, y, width, height).inflate(edgeStyle.strokeWidth / 2);
}

export function progressionConnectorsAreClear(layout: GraphLayout) {
  return !connectorConflict(layout);
}

function faceAt(endpoint: GraphPoint, outside: GraphPoint) {
  if (outside.x !== endpoint.x) return outside.x < endpoint.x ? "left" : "right";
  return outside.y < endpoint.y ? "up" : "down";
}

export function connectorConflict({ nodes, edges }: GraphLayout) {
  const boxes = new Map(
    nodes.map(({ id, position, size }) => [id, { ...position, ...size }]),
  );
  const placed: Box[] = [];
  for (const box of boxes.values()) {
    const { x, y, width, height } = box;
    if (![x, y, width, height].every(Number.isFinite) || width <= 0 || height <= 0)
      return { reason: "invalid box", edges: [] };
    if (
      placed.some(
        (b) =>
          x < b.x + b.width &&
          x + width > b.x &&
          y < b.y + b.height &&
          y + height > b.y,
      )
    )
      return { reason: "overlapping boxes", edges: [] };
    placed.push(box);
  }
  const paths = edges
    .map((edge) => {
      const route = edge.data?.route ?? [];
      const points = compactPoints(route);
      const legs = points
        .slice(1)
        .map((point, index) => [points[index], point] as const);
      if (
        !boxes.has(edge.source) ||
        !boxes.has(edge.target) ||
        !legs.length ||
        points.some((p) => !Number.isFinite(p.x) || !Number.isFinite(p.y)) ||
        legs.some(([a, b]) => a.x !== b.x && a.y !== b.y)
      )
        return;
      const path = paintedPath(edge)!;
      const painted = paintedLines(path);
      if (!painted.length) return;
      return {
        edge,
        legs,
        painted,
        straight: path.segments
          .filter((segment) => segment.type === "L")
          .map(({ start, end }) => [start, end] as const),
        approach: path.getSegment(path.segments.length - 1).length(),
      };
    })
    .filter((path) => path !== undefined);
  if (paths.length !== edges.length) {
    const valid = new Set(paths.map((p) => p.edge.id));
    return {
      reason: "missing route",
      edges: edges.filter((e) => !valid.has(e.id)).map((e) => e.id),
    };
  }

  const cardBounds = [...boxes].map(([id, box]) => [id, inflatedBox(box)] as const);
  for (const [index, { edge, legs, painted, straight, approach }] of paths.entries()) {
    const [start, next] = legs[0];
    const [before, end] = legs[legs.length - 1];
    const source = boxes.get(edge.source)!;
    const side = faceAt(end, before);
    if (
      !onFace(start, source, faceAt(start, next)) ||
      !onFace(end, boxes.get(edge.target)!, side)
    )
      return { reason: "detached endpoint", edges: [edge.id] };
    if (
      cardBounds.some(
        ([id, box]) =>
          id !== edge.source && id !== edge.target && intersects(painted, box),
      )
    )
      return { reason: "card", edges: [edge.id] };

    if (edge.fromRow && intersects(painted.slice(1), inflatedBox(source)))
      return { reason: "group row", edges: [edge.id] };
    if (edge.arrow) {
      if (approach < minimumPaintedApproach)
        return { reason: "short approach", edges: [edge.id] };
      // The route already includes the exact fan offset in the current axes.
      const envelope = inflatedBox(arrowheadBox(end, side));
      const peer = paths.find(
        (other) => edge.id !== other.edge.id && intersects(other.painted, envelope),
      );
      if (peer) return { reason: "arrowhead", edges: [edge.id, peer.edge.id] };
    }

    for (const other of paths.slice(index + 1)) {
      if ((edge.fromRow ?? edge.source) === (other.edge.fromRow ?? other.edge.source))
        continue;
      if (straight.some((leg) => other.straight.some((peer) => shareTrack(leg, peer))))
        return { reason: "shared track", edges: [edge.id, other.edge.id] };
    }
  }
}

function intersects(lines: Line[], box: Rectangle) {
  return lines.some(
    (line) =>
      box.containsPoint(line.start) ||
      box.containsPoint(line.end) ||
      box.intersectsWithLine(line)?.length,
  );
}

function shareTrack(
  [a, b]: readonly [GraphPoint, GraphPoint],
  [c, d]: readonly [GraphPoint, GraphPoint],
) {
  const axis =
    a.x === b.x && c.x === d.x && Math.abs(a.x - c.x) < edgeStyle.strokeWidth
      ? "y"
      : a.y === b.y && c.y === d.y && Math.abs(a.y - c.y) < edgeStyle.strokeWidth
        ? "x"
        : undefined;
  if (!axis) return false;
  const start = Math.max(Math.min(a[axis], b[axis]), Math.min(c[axis], d[axis]));
  const end = Math.min(Math.max(a[axis], b[axis]), Math.max(c[axis], d[axis]));
  return end - start > edgeStyle.strokeWidth;
}
