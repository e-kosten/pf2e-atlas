import { Line, Point, Rectangle, type Path } from "@antv/x6/es/geometry/index.js";
import { rounded as roundedPreset } from "@antv/x6/es/registry/connector/rounded.js";
import {
  arrowheadBox,
  compactPoints,
  connectorTarget,
  edgeStyle,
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

export function progressionConnectorsAreClear({ nodes, edges }: GraphLayout) {
  const boxes = new Map(
    nodes.map(({ id, position, size }) => [id, { ...position, ...size }]),
  );
  const paths = edges
    .map((edge) => {
      const route = edge.data?.route ?? [];
      const points = compactPoints(route);
      const legs = points
        .slice(1)
        .map((point, index) => [points[index], point] as const);
      if (!legs.length || legs.some(([a, b]) => a.x !== b.x && a.y !== b.y)) return;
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
  if (paths.length !== edges.length) return false;

  const cardBounds = [...boxes].map(([id, box]) => [id, inflatedBox(box)] as const);
  for (const [index, { edge, legs, painted, straight, approach }] of paths.entries()) {
    if (
      cardBounds.some(
        ([id, box]) =>
          id !== edge.source && id !== edge.target && intersects(painted, box),
      )
    )
      return false;

    if (edge.arrow) {
      if (approach < minimumPaintedApproach) return false;
      const [before, end] = legs[legs.length - 1];
      const side =
        before.x < end.x
          ? "left"
          : before.x > end.x
            ? "right"
            : before.y < end.y
              ? "up"
              : "down";
      const envelope = inflatedBox(
        arrowheadBox(boxes.get(edge.target)!, side, edge.data?.targetOffset),
      );
      if (
        paths.some(
          (other) => edge.id !== other.edge.id && intersects(other.painted, envelope),
        )
      )
        return false;
    }

    for (const other of paths.slice(index + 1)) {
      if (edge.source === other.edge.source) continue;
      if (straight.some((leg) => other.straight.some((peer) => shareTrack(leg, peer))))
        return false;
    }
  }
  return true;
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
