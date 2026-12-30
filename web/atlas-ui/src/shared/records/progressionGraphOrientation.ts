import type { CardSize, GraphLayout, GraphPoint, Side } from "./progressionGraphLayout";

export type GraphOrientation = "left-to-right" | "top-down";
export const defaultGraphOrientation: GraphOrientation = "left-to-right";
const storageKey = "atlas.progression.graphOrientation";

export function readGraphOrientation(): GraphOrientation {
  try {
    if (localStorage.getItem(storageKey) === "top-down") return "top-down";
  } catch {
    // The graph is usable when browser storage is unavailable.
  }
  return defaultGraphOrientation;
}

export function rememberGraphOrientation(orientation: GraphOrientation) {
  try {
    localStorage.setItem(storageKey, orientation);
  } catch {
    // The current graph still retains its orientation for this visit.
  }
}

const swapPoint = ({ x, y }: GraphPoint): GraphPoint => ({ x: y, y: x });
const swapSize = ({ width, height, ...rest }: CardSize): CardSize => ({
  ...rest,
  ...(rest.shapes && { shapes: rest.shapes.map(swapSize) }),
  width: height,
  height: width,
});
const swappedSides: Record<Side, Side> = {
  up: "left",
  down: "right",
  left: "up",
  right: "down",
};

export function sizeForGraphLayout(
  sizes: ReadonlyMap<string, CardSize>,
  orientation: GraphOrientation,
): ReadonlyMap<string, CardSize> {
  return orientation === "top-down"
    ? sizes
    : new Map([...sizes].map(([id, size]) => [id, swapSize(size)]));
}

// Placement and repair both use logical, top-down axes. Transform the
// repaired absolute endpoints along with the node boxes before painting.
export function orientGraphLayout(
  layout: GraphLayout,
  orientation: GraphOrientation,
): GraphLayout {
  if (orientation === "top-down") return layout;
  return {
    nodes: layout.nodes.map((node) => ({
      ...node,
      position: swapPoint(node.position),
      size: swapSize(node.size),
    })),
    edges: layout.edges.map((edge) => ({
      ...edge,
      sourceHandle: edge.sourceHandle && swappedSides[edge.sourceHandle],
      targetHandle: edge.targetHandle && swappedSides[edge.targetHandle],
      data: { ...edge.data, route: edge.data?.route?.map(swapPoint) },
    })),
  };
}
