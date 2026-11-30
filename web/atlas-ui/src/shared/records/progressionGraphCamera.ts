import type {
  Box,
  CardSize,
  GraphLayout,
  ProgressionNode,
} from "./progressionGraphLayout";
import type { GraphOrientation } from "./progressionGraphOrientation";

export type GraphViewport = { x: number; y: number; zoom: number };
export type PaintedGraph = { orientation: GraphOrientation; layout: GraphLayout };
export type GraphCamera = { viewport: GraphViewport; painted: PaintedGraph };
export type ExpansionFraming = { anchor: string; before: GraphLayout };

const gutter = 12;

function viewportBounds({ width, height }: CardSize): Box {
  const x = Math.min(gutter, width / 4);
  const y = Math.min(gutter, height / 4);
  return { x, y, width: width - 2 * x, height: height - 2 * y };
}

function screenBox({ position, size }: ProgressionNode, view: GraphViewport): Box {
  return {
    x: position.x * view.zoom + view.x,
    y: position.y * view.zoom + view.y,
    width: size.width * view.zoom,
    height: size.height * view.zoom,
  };
}

function union(a: Box, b: Box): Box {
  const x = Math.min(a.x, b.x);
  const y = Math.min(a.y, b.y);
  return {
    x,
    y,
    width: Math.max(a.x + a.width, b.x + b.width) - x,
    height: Math.max(a.y + a.height, b.y + b.height) - y,
  };
}

function closestTranslation(start: number, size: number, inset: number, space: number) {
  if (size > space) return (space - size) / 2 + inset - start;
  return Math.max(inset - start, Math.min(0, inset + space - start - size));
}

function revealBox(box: Box, bounds: Box, view: GraphViewport): GraphViewport {
  return {
    x: view.x + closestTranslation(box.x, box.width, bounds.x, bounds.width),
    y: view.y + closestTranslation(box.y, box.height, bounds.y, bounds.height),
    zoom: view.zoom,
  };
}

export function revealGraphCard(
  node: ProgressionNode,
  viewport: CardSize,
  view: GraphViewport,
) {
  return revealBox(screenBox(node, view), viewportBounds(viewport), view);
}

export function reorientGraphCamera(
  before: ProgressionNode | undefined,
  after: ProgressionNode,
  viewport: CardSize,
  view: GraphViewport,
): GraphViewport {
  if (!before) return revealGraphCard(after, viewport, view);
  const oldCenter = {
    x: before.position.x + before.size.width / 2,
    y: before.position.y + before.size.height / 2,
  };
  const newCenter = {
    x: after.position.x + after.size.width / 2,
    y: after.position.y + after.size.height / 2,
  };
  return revealGraphCard(after, viewport, {
    x: view.x + (oldCenter.x - newCenter.x) * view.zoom,
    y: view.y + (oldCenter.y - newCenter.y) * view.zoom,
    zoom: view.zoom,
  });
}

export function focusGraphCard(
  node: ProgressionNode,
  viewport: CardSize,
): GraphViewport {
  const bounds = viewportBounds(viewport);
  const { position, size } = node;
  const zoom = Math.min(1, bounds.width / size.width, bounds.height / size.height);
  return {
    x: viewport.width / 2 - (position.x + size.width / 2) * zoom,
    y: viewport.height / 2 - (position.y + size.height / 2) * zoom,
    zoom,
  };
}

export function frameGraphExpansion(
  { anchor, before }: ExpansionFraming,
  after: GraphLayout,
  viewport: CardSize,
  view: GraphViewport,
) {
  const origin = after.nodes.find(({ id }) => id === anchor);
  if (!origin) return;
  const previousNodes = new Set(before.nodes.map(({ id }) => id));
  const previousEdges = new Set(before.edges.map(({ id }) => id));
  const related = new Set<string>();
  for (const { id, source, target } of after.edges) {
    if (previousEdges.has(id)) continue;
    related.add(source);
    related.add(target);
  }
  const byExpansion = after.nodes.filter(
    ({ id }) => !previousNodes.has(id) || related.has(id),
  );
  if (!byExpansion.length) return;
  const bounds = viewportBounds(viewport);
  const anchorBox = screenBox(origin, view);
  const region = byExpansion.reduce(
    (box, node) => union(box, screenBox(node, view)),
    anchorBox,
  );
  const oversized = region.width > bounds.width || region.height > bounds.height;
  const next = revealBox(oversized ? anchorBox : region, bounds, view);
  const offscreen =
    oversized &&
    byExpansion.some((node) => {
      const box = screenBox(node, next);
      return (
        box.x < bounds.x ||
        box.y < bounds.y ||
        box.x + box.width > bounds.x + bounds.width ||
        box.y + box.height > bounds.y + bounds.height
      );
    });
  return { view: next, offscreen };
}
