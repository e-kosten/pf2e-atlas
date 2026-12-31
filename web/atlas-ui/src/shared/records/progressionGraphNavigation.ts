import type { GraphViewport } from "./progressionGraphCamera";
import type {
  Box,
  CardSize,
  GraphLayout,
  GraphPoint,
  ProgressionNode,
} from "./progressionGraphLayout";
import { drawnCards } from "./progressionGraphDisplay";
import { isJoin } from "./progressionGraphModel";
import { cardContext } from "./progressionGraphPresentation";

export function navigationCards(layout: GraphLayout) {
  const groups = new Map<string, string>();
  for (const { id, data } of layout.nodes) {
    if (data.kind === "group")
      for (const member of data.members) groups.set(member.id, id);
  }
  return drawnCards(layout)
    .map((node) => {
      const { id, position, size, data } = node;
      const label = isJoin(data)
        ? undefined
        : [data.label, cardContext(data)].filter(Boolean).join(" · ");
      return {
        node,
        id,
        group: groups.get(id),
        label,
        x: position.x + size.width / 2,
        y: position.y + size.height / 2,
      };
    })
    .sort((a, b) => a.y - b.y || a.x - b.x || a.id.localeCompare(b.id));
}

type Cards = ReturnType<typeof navigationCards>;

export function neighbor(cards: Cards, id: string, key: string) {
  const index = cards.findIndex((c) => c.id === id);
  const here = cards[index];
  if (!here) return;
  if (key === "[" || key === "]") return cards[index + (key === "[" ? -1 : 1)]?.id;
  const vertical = key === "ArrowUp" || key === "ArrowDown";
  const sign = key === "ArrowUp" || key === "ArrowLeft" ? -1 : 1;
  let best: string | undefined;
  let score = Infinity;
  for (const card of cards) {
    const dx = card.x - here.x;
    const dy = card.y - here.y;
    const ahead = sign * (vertical ? dy : dx);
    const across = Math.abs(vertical ? dx : dy);
    if (ahead < 1 || (here.group && here.group === card.group && across > ahead))
      continue;
    const cost = ahead + 3 * across;
    if (cost < score) {
      best = card.id;
      score = cost;
    }
  }
  return best;
}

export function centerOf(view: GraphViewport, size: CardSize): GraphViewport {
  return {
    x: (size.width / 2 - view.x) / view.zoom,
    y: (size.height / 2 - view.y) / view.zoom,
    zoom: view.zoom,
  };
}

export function viewAt(center: GraphViewport, size: CardSize): GraphViewport {
  return {
    x: size.width / 2 - center.x * center.zoom,
    y: size.height / 2 - center.y * center.zoom,
    zoom: center.zoom,
  };
}

export function samePosition(a: GraphViewport, b: GraphViewport) {
  return (
    Math.abs(a.x - b.x) < 0.001 && Math.abs(a.y - b.y) < 0.001 && a.zoom === b.zoom
  );
}

export function overviewBounds(layout: GraphLayout): Box {
  let x = Infinity,
    y = Infinity,
    right = -Infinity,
    bottom = -Infinity;
  function include(p: GraphPoint) {
    x = Math.min(x, p.x);
    y = Math.min(y, p.y);
    right = Math.max(right, p.x);
    bottom = Math.max(bottom, p.y);
  }
  for (const { position, size } of layout.nodes) {
    include(position);
    include({ x: position.x + size.width, y: position.y + size.height });
  }
  for (const edge of layout.edges) edge.data?.route?.forEach(include);
  if (!Number.isFinite(x)) return { x: 0, y: 0, width: 1, height: 1 };
  return { x, y, width: Math.max(1, right - x), height: Math.max(1, bottom - y) };
}

export function clipped(
  bounds: Box,
  view: GraphViewport,
  size: CardSize,
  tolerance: number,
) {
  return (
    bounds.x * view.zoom + view.x < -tolerance ||
    bounds.y * view.zoom + view.y < -tolerance ||
    (bounds.x + bounds.width) * view.zoom + view.x > size.width + tolerance ||
    (bounds.y + bounds.height) * view.zoom + view.y > size.height + tolerance
  );
}

export function mapProjection(bounds: Box, size: CardSize) {
  const scale = Math.min(
    (size.width - 16) / bounds.width,
    (size.height - 16) / bounds.height,
  );
  const x = (size.width - bounds.width * scale) / 2 - bounds.x * scale;
  const y = (size.height - bounds.height * scale) / 2 - bounds.y * scale;
  return {
    scale,
    x,
    y,
    world(point: GraphPoint) {
      return { x: (point.x - x) / scale, y: (point.y - y) / scale };
    },
    window(view: GraphViewport, viewport: CardSize) {
      const left = x - (view.x * scale) / view.zoom;
      const top = y - (view.y * scale) / view.zoom;
      const width = (viewport.width * scale) / view.zoom;
      const height = (viewport.height * scale) / view.zoom;
      const limit = (pos: number, extent: number) =>
        Math.min(extent - 3, Math.max(3, pos));
      const l = limit(left, size.width),
        t = limit(top, size.height);
      return {
        x: l,
        y: t,
        width: Math.max(2, limit(left + width, size.width) - l),
        height: Math.max(2, limit(top + height, size.height) - t),
      };
    },
  };
}

export type Side = "left" | "right" | "top" | "bottom";
export function outsideSide(
  { position, size }: Pick<ProgressionNode, "position" | "size">,
  view: GraphViewport,
  viewport: CardSize,
): Side | undefined {
  const x = view.x + view.zoom * position.x,
    y = view.y + view.zoom * position.y;
  const horizontal = Math.max(-x - size.width * view.zoom, x - viewport.width);
  const vertical = Math.max(-y - size.height * view.zoom, y - viewport.height);
  if (Math.max(horizontal, vertical) < 1) return;
  if (horizontal / viewport.width >= vertical / viewport.height)
    return x < 0 ? "left" : "right";
  return y < 0 ? "top" : "bottom";
}

export function nodeCenter({ position, size }: ProgressionNode) {
  return { x: position.x + size.width / 2, y: position.y + size.height / 2 };
}

// Try a small set of fixed positions so the cue stays still during a pan.
// Reserve the maximum CSS chip footprint and the bottom-right map corner.
export function cuePosition(
  side: Side,
  view: GraphViewport,
  { width, height }: CardSize,
  cards: readonly (ProgressionNode | undefined)[],
  map: boolean,
) {
  const vertical = side === "left" || side === "right";
  const w = Math.min(192, width * 0.3),
    h = 40;
  const limit = vertical ? height : width;
  const half = (vertical ? h : w) / 2;
  const positions = [0.5, 0.3, 0.7, 0.16, 0.84].map((r) =>
    Math.max(half + 7, Math.min(limit - half - 7, limit * r)),
  );
  for (const point of positions) {
    const x = vertical ? (side === "left" ? 7 : width - w - 7) : point - w / 2;
    const y = vertical ? point - h / 2 : side === "top" ? 7 : height - h - 7;
    if (map && x + w > width - Math.min(180, width * 0.55) - 12 && y + h > height - 130)
      continue;
    if (
      cards.every(
        (c) =>
          !c ||
          view.x + view.zoom * c.position.x > x + w + 3 ||
          view.y + view.zoom * c.position.y > y + h + 3 ||
          view.x + view.zoom * (c.position.x + c.size.width) < x - 3 ||
          view.y + view.zoom * (c.position.y + c.size.height) < y - 3,
      )
    )
      return point;
  }
  return positions[1];
}
