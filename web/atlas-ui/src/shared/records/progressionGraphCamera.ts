import type {
  Box,
  CardSize,
  GraphLayout,
  ProgressionEdge,
  ProgressionNode,
} from "./progressionGraphLayout";
import { displayedCard, displayedConnector } from "./progressionGraphDisplay";
import type { GraphOrientation } from "./progressionGraphOrientation";

export type GraphViewport = { x: number; y: number; zoom: number };
export type PaintedGraph = {
  orientation: GraphOrientation;
  layout: GraphLayout;
  layoutRevision?: symbol;
};
export type GraphCamera = { viewport: GraphViewport; painted: PaintedGraph };
export type ExpansionFraming = {
  anchor: string;
  before: GraphLayout;
  changed?: ReadonlySet<string>;
};

const gutter = 12;

function viewportBounds({ width, height }: CardSize): Box {
  const x = Math.min(gutter, width / 4);
  const y = Math.min(gutter, height / 4);
  return { x, y, width: width - 2 * x, height: height - 2 * y };
}

function nodeBox({ position, size }: ProgressionNode): Box {
  return { ...position, ...size };
}

function screenBox(box: Box, view: GraphViewport): Box {
  return {
    x: box.x * view.zoom + view.x,
    y: box.y * view.zoom + view.y,
    width: box.width * view.zoom,
    height: box.height * view.zoom,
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

function containsBox(bounds: Box, box: Box) {
  return (
    box.x >= bounds.x &&
    box.y >= bounds.y &&
    box.x + box.width <= bounds.x + bounds.width &&
    box.y + box.height <= bounds.y + bounds.height
  );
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

// A stack can be much larger than the viewport. Its heading action is
// measured in screen coordinates and only needs a pan when clipped.
export function revealGraphControl(box: Box, viewport: CardSize, view: GraphViewport) {
  return containsBox({ x: 0, y: 0, ...viewport }, box)
    ? view
    : revealBox(box, viewportBounds(viewport), view);
}

export function revealGraphCard(
  node: ProgressionNode,
  viewport: CardSize,
  view: GraphViewport,
) {
  return revealBox(screenBox(nodeBox(node), view), viewportBounds(viewport), view);
}

// Fresh visits keep the selected card legible. Explicit Fit and restored
// cameras never use this minimum.
export function initialGraphView(
  selected: ProgressionNode,
  viewport: CardSize,
  fitted: GraphViewport,
) {
  const zoom = Math.min(0.9, focusGraphCard(selected, viewport).zoom);
  if (fitted.zoom >= zoom) return fitted;
  const scale = zoom / fitted.zoom;
  return revealGraphCard(selected, viewport, {
    zoom,
    x: viewport.width / 2 + (fitted.x - viewport.width / 2) * scale,
    y: viewport.height / 2 + (fitted.y - viewport.height / 2) * scale,
  });
}

export function reorientGraphCamera(
  before: ProgressionNode | undefined,
  after: ProgressionNode,
  viewport: CardSize,
  view: GraphViewport,
): GraphViewport {
  return reorientBox(before && nodeBox(before), nodeBox(after), viewport, view);
}

export function reorientGraphConnector(
  before: ProgressionEdge | undefined,
  after: ProgressionEdge,
  viewport: CardSize,
  view: GraphViewport,
): GraphViewport {
  const bounds = connectorRouteBounds(after);
  return bounds
    ? reorientBox(before && connectorRouteBounds(before), bounds, viewport, view)
    : view;
}

function connectorRouteBounds(edge: ProgressionEdge) {
  const points = edge.data?.route;
  if (!points?.length) return;
  const [first, ...rest] = points;
  return rest.reduce<Box>(
    (box, point) => union(box, { ...point, width: 0, height: 0 }),
    {
      ...first,
      width: 0,
      height: 0,
    },
  );
}

function reorientBox(
  before: Box | undefined,
  after: Box,
  viewport: CardSize,
  view: GraphViewport,
): GraphViewport {
  const anchored = before
    ? {
        x:
          view.x +
          (before.x + before.width / 2 - after.x - after.width / 2) * view.zoom,
        y:
          view.y +
          (before.y + before.height / 2 - after.y - after.height / 2) * view.zoom,
        zoom: view.zoom,
      }
    : view;
  return revealBox(screenBox(after, anchored), viewportBounds(viewport), anchored);
}

export function focusGraphCard(
  node: ProgressionNode,
  viewport: CardSize,
): GraphViewport {
  return focusBox(nodeBox(node), viewport);
}

export function focusGraphConnector(
  path: Box,
  endpoints: readonly ProgressionNode[],
  viewport: CardSize,
  view?: GraphViewport,
): GraphViewport {
  const box = endpoints.reduce((region, node) => union(region, nodeBox(node)), path);
  const fitted = focusBox(box, viewport, view?.zoom);
  if (!view || fitted.zoom < view.zoom) return fitted;
  return revealBox(screenBox(box, view), viewportBounds(viewport), view);
}

function focusBox(box: Box, viewport: CardSize, maxZoom = 1): GraphViewport {
  const bounds = viewportBounds(viewport);
  const zoom = Math.min(maxZoom, bounds.width / box.width, bounds.height / box.height);
  return {
    x: viewport.width / 2 - (box.x + box.width / 2) * zoom,
    y: viewport.height / 2 - (box.y + box.height / 2) * zoom,
    zoom,
  };
}

export function frameGraphExpansion(
  { anchor, before, changed }: ExpansionFraming,
  after: GraphLayout,
  viewport: CardSize,
  view: GraphViewport,
) {
  const origin = displayedCard(after, anchor);
  if (!origin) return;
  // Compare the actual relationships and cards. Forming or dissolving a
  // stack can replace every painted edge and card without adding a branch.
  const related = new Set(changed);
  function includeNewConnection(id: string, source: string, target: string) {
    if (displayedConnector(before, id)) return;
    related.add(source);
    related.add(target);
  }
  for (const edge of after.edges) {
    if (edge.group) {
      for (const { relation } of edge.group.members)
        includeNewConnection(relation.id, relation.source, relation.target);
    } else includeNewConnection(edge.id, edge.fromRow ?? edge.source, edge.target);
  }
  const affected = (id: string) => related.has(id) || !displayedCard(before, id);
  const byExpansion = after.nodes.flatMap((node) => {
    if (node.data.kind !== "group") return affected(node.id) ? [node] : [];
    const changed = node.data.members.filter(({ id }) => affected(id));
    if (changed.length === node.data.members.length) return [node];
    return changed.map(({ id }) => displayedCard(after, id)!);
  });
  if (!byExpansion.length) return;
  const bounds = viewportBounds(viewport);
  const anchorBox = screenBox(nodeBox(origin), view);
  const region = byExpansion.reduce(
    (box, node) => union(box, screenBox(nodeBox(node), view)),
    anchorBox,
  );
  const screen = { x: 0, y: 0, ...viewport };
  if (containsBox(screen, region)) return { view, offscreen: false };
  // If the whole branch fits, let it use the gutter before hiding cards.
  // revealBox centers a region that exceeds the padded bounds on either axis.
  const oversized = region.width > viewport.width || region.height > viewport.height;
  if (!oversized) return { view: revealBox(region, bounds, view), offscreen: false };

  // A restored or fullscreen camera can leave the card inside the gutter.
  // When the branch cannot fit, pan only if the card itself is clipped.
  let next = containsBox(screen, anchorBox) ? view : revealBox(anchorBox, bounds, view);
  // On a small canvas a tall rail may leave only its edge visible. Use
  // spare space to expose the new controls while keeping the anchor in view.
  if (byExpansion.some((node) => node.size.memberBoxes)) {
    const proposed = revealBox(region, screen, view);
    next = revealBox(screenBox(nodeBox(origin), proposed), screen, proposed);
  }
  const offscreen = byExpansion.some(
    (node) => !containsBox(bounds, screenBox(nodeBox(node), next)),
  );
  return { view: next, offscreen };
}
