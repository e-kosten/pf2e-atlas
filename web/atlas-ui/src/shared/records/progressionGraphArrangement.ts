import {
  orientGraphLayout,
  type GraphOrientation,
} from "./progressionGraphOrientation";
import { isJoin } from "./progressionGraphModel";
import { packInputs } from "./progressionGraphFan";
import { connectorConflict } from "./progressionGraphConnectors";
import {
  separateStacks,
  type DisplayGraph,
  type DisplayRelation,
} from "./progressionGraphDisplay";
import {
  accessFans,
  denseInputCount,
  layoutProgression,
  NoPlacement,
  reroute,
  placementPenalty,
  type GraphPoint,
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

function schedulePorts(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, CardSize>,
  orientation: GraphOrientation = "top-down",
): DisplayGraph | undefined {
  // Member bounds stay in screen coordinates for the camera. A slot's
  // outgoing port is always on the logical x axis, even on a vertical rail.
  let relations: Map<string, DisplayRelation> | undefined;
  for (const [key, edge] of graph.relations) {
    if (!edge.fromRow) continue;
    const slot = sizes.get(edge.source)?.memberBoxes?.get(edge.fromRow);
    if (!slot) return;
    const fromPort =
      orientation === "left-to-right"
        ? slot.y + slot.height / 2
        : slot.x + slot.width / 2;
    relations ??= new Map(graph.relations);
    relations.set(key, { ...edge, fromPort });
  }
  return relations ? { ...graph, relations } : graph;
}

// Member bounds are measured in physical axes even in the logical layout.
function offset(size: CardSize, id: string, orientation?: GraphOrientation) {
  const member = size.memberBoxes?.get(id);
  if (!member) return { x: size.width / 2, y: size.height / 2 };
  const x = member.x + member.width / 2,
    y = member.y + member.height / 2;
  return orientation === "left-to-right" ? { x: y, y: x } : { x, y };
}

function centerOf(
  layout: GraphLayout | undefined,
  id: string,
  orientation?: GraphOrientation,
) {
  const node = layout?.nodes.find((n) => n.id === id || n.size.memberBoxes?.has(id));
  if (!node) return;
  const local = offset(node.size, id, orientation);
  return { x: node.position.x + local.x, y: node.position.y + local.y };
}

function better(candidate: number[], best?: number[]) {
  if (!best) return true;
  const first = candidate.findIndex((n, i) => n !== best[i]);
  return first !== -1 && candidate[first] < best[first];
}

/** Compare complete, cleared drawings, including the packing shortcuts.
 * A compact drawing cannot buy a jump of an unrelated branch. */
export async function arrangeDrawing(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, CardSize>,
  options: Arrangement,
) {
  const {
    viewport,
    previous,
    orientation,
    current = () => true,
    anchor: requested,
  } = options;
  const stable = previous && options.change !== "reflow" && options.change !== "hide";
  const prior = new Map(previous?.nodes.map((n) => [n.id, n]));
  const origin = centerOf(previous, requested, orientation);
  const penalty = placementPenalty(previous);
  const variants = new Map<string, CardSize[]>();
  const unchanged = new Set<string>();
  let container: string | undefined;
  for (const [id, item] of graph.items) {
    if (item.kind !== "group") continue;
    const size = sizes.get(id);
    if (size?.memberBoxes?.has(requested)) container = id;
    const old = stable && prior.get(id);
    if (old && old.data.kind === "group") {
      const before = old.data.members;
      if (
        item.members.length === before.length &&
        item.members.every((m, i) => m.id === before[i].id)
      )
        unchanged.add(id);
    }
    if (item.role === "schedule" || !size?.shapes) continue;
    const { shapes, ...first } = size;
    const choices = [first, ...shapes];
    const score = (s: CardSize) =>
      Math.max(
        s.width / Math.max(1, (viewport?.width ?? 650) - 52),
        s.height / Math.max(1, (viewport?.height ?? 900) - 52),
      );
    const keep = old && choices.find((s) => s.columns === old.size.columns);
    choices.sort((a, b) => score(a) - score(b));
    if (keep && (unchanged.has(id) || score(keep) <= 1))
      choices.unshift(...choices.splice(choices.indexOf(keep), 1));
    variants.set(id, choices);
  }

  let best: GraphLayout | undefined;
  let cost: number[] | undefined;
  let bestFits = false;
  function rank(result: GraphLayout) {
    const now = centerOf(result, requested, orientation);
    if (origin && !now) return;
    const dx = now && origin ? now.x - origin.x : 0,
      dy = now && origin ? now.y - origin.y : 0;
    let moved = 0,
      travel = 0,
      reshaped = 0;
    if (stable)
      for (const n of result.nodes) {
        const old = prior.get(n.id);
        if (
          !old ||
          isJoin(n.data) ||
          n.id === requested ||
          (n.data.kind === "group" && !unchanged.has(n.id))
        )
          continue;
        if (n.size.columns !== old.size.columns) reshaped++;
        const x =
          n.position.x - old.position.x + (n.size.width - old.size.width) / 2 - dx;
        const y =
          n.position.y - old.position.y + (n.size.height - old.size.height) / 2 - dy;
        if (Math.abs(x) > 1 || Math.abs(y) > 1) {
          moved++;
          travel += Math.hypot(x, y);
        }
      }
    const overflow = viewport ? extent(result.nodes, viewport) : 1;
    const drift = Math.max(0, Math.hypot(dx, dy) - 1);
    const { issues, changedRoutes } = penalty(result);
    const value = [issues, drift, moved, travel, reshaped, overflow, changedRoutes];
    if (better(value, cost)) {
      best = result;
      bestFits = overflow <= 1;
      cost = value;
    }
    return issues === 0 && drift === 0 && !moved && !reshaped && overflow <= 1;
  }
  async function consider(
    drawing: DisplayGraph,
    measured: ReadonlyMap<string, CardSize>,
  ) {
    if (!current()) return;
    const anchor = container && drawing.items.has(container) ? container : requested;
    const connected = schedulePorts(drawing, measured, orientation);
    if (!connected) return;
    const size = measured.get(anchor);
    const local = size && offset(size, requested, orientation);
    const center =
      origin && local && size
        ? {
            x: origin.x + size.width / 2 - local.x,
            y: origin.y + size.height / 2 - local.y,
          }
        : undefined;
    return routeDrawing(connected, measured, { ...options, anchor }, center, rank);
  }
  // Keep short branches separate when the full drawing fits. Do not
  // attempt a huge individual fan unless compact routing actually failed.
  if (variants.size && viewport) {
    const small = separateStacks(
      graph,
      (g, id) => !unchanged.has(id) && g.role !== "schedule" && g.members.length <= 4,
    );
    if (small) {
      const measured = new Map(sizes);
      for (const [id, choices] of variants) measured.set(id, choices[0]);
      if (await consider(small, measured)) return best;
      if (!bestFits) {
        best = undefined;
        cost = undefined;
      }
    }
  }
  const attempts = Math.max(1, ...[...variants.values()].map((v) => v.length));
  for (let index = 0; index < attempts && current(); index++) {
    const measured = new Map(sizes);
    // Once a placement succeeds, keep untouched groups at their prior shape.
    // Don't rerun the first pass when the edited groups run out of variants.
    let alternative = false;
    for (const [id, choices] of variants) {
      const choice = unchanged.has(id) && best ? choices[0] : choices[index];
      if (choice && choice !== choices[0]) alternative = true;
      measured.set(id, choice ?? choices[0]);
    }
    if (index && !alternative) break;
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
  center: GraphPoint | undefined,
  rank: (layout: GraphLayout) => boolean | undefined,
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
  if (viewport && !wider && current()) {
    const compact = packInputs(graph, sizes, viewport, anchor, previous);
    if (compact && !conflictFor(compact) && rank(compact)) return true;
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
        center,
        current,
      );
    } catch (error) {
      if (error instanceof NoPlacement) continue;
      throw error;
    }
    if (!current()) return;
    let valid = false;
    for (const trial of [
      candidate,
      ...(viewport && !gap && change !== "collapse"
        ? [
            packStackPaths(graph, candidate),
            packLeaves(graph, candidate, viewport, anchor, previous),
          ]
        : []),
    ]) {
      if (!trial) continue;
      const safe = accept(trial);
      if (!safe) continue;
      valid = true;
      if (rank(safe)) return true;
    }
    if (valid) return false;
  }
}
