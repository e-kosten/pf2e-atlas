import {
  orientGraphLayout,
  type GraphOrientation,
} from "./progressionGraphOrientation";
import { connectorConflict } from "./progressionGraphConnectors";
import type { DisplayGraph } from "./progressionGraphDisplay";
import {
  layoutProgression,
  NoPlacement,
  reroute,
  packLeaves,
  type GraphLayout,
  type LayoutChange,
  type CardSize,
} from "./progressionGraphLayout";

/** Work in logical top-down coordinates until the entire frame is safe.
 * The live canvas and the previous frame never participate in trial paint. */
export async function arrangeDrawing(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, CardSize>,
  {
    previous,
    anchor,
    change,
    viewport,
    orientation = "top-down",
    wider = false,
    current = () => true,
  }: {
    previous?: GraphLayout;
    anchor: string;
    change?: LayoutChange;
    viewport?: CardSize;
    orientation?: GraphOrientation;
    wider?: boolean;
    current?: () => boolean;
  },
) {
  const tried = new Set<string>();
  const conflictFor = (layout: GraphLayout) =>
    connectorConflict(layout) ??
    (orientation === "left-to-right"
      ? connectorConflict(orientGraphLayout(layout, orientation))
      : undefined);
  const accept = (candidate: GraphLayout) => {
    if (
      candidate.nodes.length !== graph.items.size ||
      candidate.edges.length !== graph.relations.size
    )
      return;
    const conflict = conflictFor(candidate);
    if (!conflict) return candidate;
    if (!conflict.edges.length) return;
    const stamp = JSON.stringify([
      candidate.nodes.map((n) => n.position),
      candidate.edges.map((e) => e.data?.route),
    ]);
    if (tried.has(stamp)) return;
    tried.add(stamp);
    const repaired = reroute(candidate, conflict.edges);
    if (!conflictFor(repaired)) return repaired;
  };
  // A retry reserves new space rather than replaying the same deterministic
  // rejection. Fresh passes reset all ports, including those on fixed cards.
  const gaps = wider ? [108, 168] : [undefined, 52, 76];
  for (const gap of gaps) {
    if (!current()) return;
    let candidate: GraphLayout;
    try {
      candidate = await layoutProgression(
        graph,
        sizes,
        previous,
        anchor,
        gap ? "reflow" : change,
        gap,
      );
    } catch (error) {
      if (error instanceof NoPlacement) continue;
      throw error;
    }
    if (!current()) return;
    if (viewport && !gap && change !== "collapse") {
      const packed = packLeaves(graph, candidate, viewport, anchor, previous);
      const compact = packed && accept(packed);
      if (compact) return compact;
    }
    const safe = accept(candidate);
    if (safe) return safe;
  }
}
