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

export async function repairProgressionConnectors(
  layout: GraphLayout,
): Promise<GraphLayout | undefined> {
  const boxes = new Map(
    layout.nodes.map(({ id, position, size }) => [id, { ...position, ...size }]),
  );
  const invalid = invalidConnectors(layout.edges, boxes);
  if (!invalid.size) return layout;

  const proposals = await import("./progressionGraphLibavoid")
    .then(({ routeLibavoidCandidates }) => routeLibavoidCandidates(layout))
    .catch(() => undefined);
  if (!proposals) return;
  const replacements = new Map(proposals.map((edge) => [edge.id, edge]));
  const mix = (affected: ReadonlySet<string>) =>
    layout.edges.map((edge) =>
      affected.has(edge.id) ? (replacements.get(edge.id) ?? edge) : edge,
    );

  const narrow = mix(invalid);
  const remaining = invalidConnectors(narrow, boxes);
  if (!remaining.size) return { ...layout, edges: narrow };

  // A repair can affect another connector's landing or a shared run. Allow
  // one retry with the conflicting connectors and their immediate peers.
  const conflicts = layout.edges.filter(
    ({ id }) => invalid.has(id) || remaining.has(id),
  );
  const affected = new Set(
    layout.edges
      .filter((edge) =>
        conflicts.some(
          ({ source, target }) => source === edge.source || target === edge.target,
        ),
      )
      .map(({ id }) => id),
  );
  if (affected.size > invalid.size) {
    const expanded = mix(affected);
    if (!invalidConnectors(expanded, boxes).size) return { ...layout, edges: expanded };
  }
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

function invalidConnectors(edges: ProgressionEdge[], boxes: ReadonlyMap<string, Box>) {
  const invalid = new Set<string>();
  const paths = edges.map((edge) => {
    const route = edge.data?.route ?? [];
    const points = compactPoints(route);
    const legs = points.slice(1).map((point, index) => [points[index], point] as const);
    if (!legs.length || legs.some(([a, b]) => a.x !== b.x && a.y !== b.y)) {
      invalid.add(edge.id);
      return { edge, legs, painted: [], straight: [], approach: 0 };
    }
    const path = paintedPath(edge)!;
    const painted = paintedLines(path);
    if (!painted.length) invalid.add(edge.id);
    return {
      edge,
      legs,
      painted,
      straight: path.segments
        .filter((segment) => segment.type === "L")
        .map(({ start, end }) => [start, end] as const),
      approach: path.getSegment(path.segments.length - 1).length(),
    };
  });

  const cardBounds = [...boxes].map(([id, box]) => [id, inflatedBox(box)] as const);
  for (const [index, { edge, legs, painted, straight, approach }] of paths.entries()) {
    if (
      cardBounds.some(
        ([id, box]) =>
          id !== edge.source && id !== edge.target && intersects(painted, box),
      )
    )
      invalid.add(edge.id);

    if (edge.arrow && legs.length) {
      if (approach < minimumPaintedApproach) invalid.add(edge.id);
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
      for (const other of paths)
        if (edge.id !== other.edge.id && intersects(other.painted, envelope))
          invalid.add(other.edge.id);
    }

    for (const other of paths.slice(index + 1)) {
      if (edge.source === other.edge.source) continue;
      if (!straight.some((leg) => other.straight.some((peer) => shareTrack(leg, peer))))
        continue;
      invalid.add(edge.id);
      invalid.add(other.edge.id);
    }
  }
  return invalid;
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
