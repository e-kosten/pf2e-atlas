import {
  orientGraphLayout,
  type GraphOrientation,
} from "./progressionGraphOrientation";
import { packInputs } from "./progressionGraphFan";
import { connectorConflict } from "./progressionGraphConnectors";
import { separateStacks, type DisplayGraph } from "./progressionGraphDisplay";
import {
  accessFans,
  denseInputCount,
  layoutProgression,
  NoPlacement,
  reroute,
  packLeaves,
  packStackPaths,
  type GraphLayout,
  type LayoutChange,
  type CardSize,
} from "./progressionGraphLayout";

type Arrangement = Parameters<typeof routeDrawing>[2];

function extent(nodes: GraphLayout["nodes"], viewport: CardSize) {
  const w =
    Math.max(...nodes.map((n) => n.position.x + n.size.width)) -
    Math.min(...nodes.map((n) => n.position.x));
  const h =
    Math.max(...nodes.map((n) => n.position.y + n.size.height)) -
    Math.min(...nodes.map((n) => n.position.y));
  return Math.max(
    w / Math.max(1, viewport.width - 52),
    h / Math.max(1, viewport.height - 52),
  );
}

/** Try a small number of complete drawings. Pick a shape locally for each
 * stack, avoiding a Cartesian product when several levels are expanded. */
export async function arrangeDrawing(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, CardSize>,
  options: Arrangement,
) {
  const { viewport, previous, current = () => true } = options;
  const variants = new Map<string, CardSize[]>();
  const prior = new Map(previous?.nodes.map((n) => [n.id, n]));
  for (const [id, item] of graph.items) {
    const size = sizes.get(id);
    if (item.kind !== "group" || item.schedule || !size?.shapes) continue;
    const { shapes, ...first } = size;
    const choices = [first, ...shapes];
    const score = (s: CardSize) =>
      Math.max(
        s.width / Math.max(1, (viewport?.width ?? 650) - 52),
        s.height / Math.max(1, (viewport?.height ?? 900) - 52),
      );
    choices.sort((a, b) => score(a) - score(b));
    variants.set(id, choices);
  }
  let best: GraphLayout | undefined;
  let cost = Infinity;
  async function consider(
    drawing: DisplayGraph,
    measured: ReadonlyMap<string, CardSize>,
  ) {
    if (!current()) return;
    const anchorItem = graph.items.get(options.anchor);
    const anchor =
      drawing.items.has(options.anchor) || anchorItem?.kind !== "group"
        ? options.anchor
        : anchorItem.members[0].relation.target;
    const result = await routeDrawing(drawing, measured, { ...options, anchor });
    if (!result || !current()) return;
    const overflow = viewport ? extent(result.nodes, viewport) : 1;
    const moved = result.nodes.filter((n) => {
      const old = prior.get(n.id);
      return (
        old && (old.position.x !== n.position.x || old.position.y !== n.position.y)
      );
    }).length;
    const value = Math.max(1, overflow) + (0.025 * moved) / result.nodes.length;
    if (value < cost) {
      cost = value;
      best = result;
    }
    return overflow <= 1;
  }
  // Keep short branches separate when the full drawing fits. Do not
  // attempt a huge individual fan unless compact routing actually failed.
  if (variants.size && viewport) {
    const small = separateStacks(graph, (g) => !g.schedule && g.members.length <= 4);
    if (small) {
      const measured = new Map(sizes);
      for (const [id, choices] of variants) measured.set(id, choices[0]);
      if (await consider(small, measured)) return best;
    }
  }
  const attempts = Math.max(1, ...[...variants.values()].map((v) => v.length));
  for (let index = 0; index < attempts && current(); index++) {
    const measured = new Map(sizes);
    for (const [id, choices] of variants)
      measured.set(id, choices[index] ?? choices[0]);
    if (await consider(graph, measured)) break;
  }
  if (best || !current()) return best;
  const separate = separateStacks(graph);
  if (separate && [...separate.items.keys()].every((id) => sizes.has(id)))
    await consider(separate, sizes);
  return best;
}

/** Work in logical top-down coordinates until the entire frame is safe.
 * The live canvas and the previous frame never participate in trial paint. */
async function routeDrawing(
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
): Promise<GraphLayout | undefined> {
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
  if (viewport && !wider && current()) {
    const compact = packInputs(graph, sizes, viewport, anchor, previous);
    if (compact && !conflictFor(compact)) return compact;
  }
  // A new branch may invalidate a packed fan. Its side-facing positions
  // cannot support a row of ports on the main face.
  const unfold =
    previous &&
    [...accessFans(previous.edges).values()].some(
      (inputs) =>
        inputs.length >= denseInputCount && inputs.some((e) => e.targetHandle !== "up"),
    );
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
        gap || unfold ? "reflow" : change,
        gap,
      );
    } catch (error) {
      if (error instanceof NoPlacement) continue;
      throw error;
    }
    if (!current()) return;
    if (viewport && !gap && change !== "collapse") {
      const path = packStackPaths(graph, candidate);
      if (path && extent(path.nodes, viewport) < extent(candidate.nodes, viewport)) {
        const compact = accept(path);
        if (compact) return compact;
      }
      const packed = packLeaves(graph, candidate, viewport, anchor, previous);
      const compact = packed && accept(packed);
      if (compact) return compact;
    }
    const safe = accept(candidate);
    if (safe) return safe;
  }
}
