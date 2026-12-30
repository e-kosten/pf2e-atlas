import { isJoin } from "./progressionGraphModel";
import type { DisplayGraph } from "./progressionGraphDisplay";
import {
  accessFans,
  inputExtent,
  alignPositions,
  denseInputCount,
  describeRelation,
  inputGap,
  layoutNodes,
  orderedInputs,
  type Box,
  type CardSize,
  type GraphLayout,
  type ProgressionEdge,
} from "./progressionGraphLayout";

const cardGap = 16;

/** When many independent providers feed one item, keep the established
 * path straight and fold the other inputs around its two flanks. Complex
 * networks still use layered placement and the same ordered channels. */
export function packInputs(
  graph: DisplayGraph,
  sizes: ReadonlyMap<string, CardSize>,
  viewport: CardSize,
  anchor: string,
  previous?: GraphLayout,
): GraphLayout | undefined {
  const relations = [...graph.relations.values()];
  const fan = [...accessFans(relations).values()].find(
    (inputs) => inputs.length >= denseInputCount,
  );
  if (!fan || relations.length !== graph.items.size - 1) return;
  if ([...graph.items.values()].some((item) => item.kind === "group" || isJoin(item)))
    return;
  const edges = relations.map((e) => describeRelation(graph, e));
  if (edges.some((e) => !e.arrow || e.fromPort || e.toPort)) return;
  const target = fan[0].target;
  const others = edges.filter((e) => e.target !== target);
  const inputs = edges.filter((e) => e.target === target);
  const middle =
    inputs.find((e) => others.some((other) => other.target === e.source)) ?? inputs[0];
  const leaves = inputs.filter((e) => e !== middle);
  // A provider on a side can continue outward to a separate destination.
  // Keep that destination out of the channels leading to the shared target.
  const branches = new Map<string, ProgressionEdge>();
  const rest = others.filter((edge) => {
    if (!leaves.some((input) => input.source === edge.source)) return true;
    branches.set(edge.source, edge);
    return false;
  });
  const chain = [middle.source, target];
  for (let i = 0; i < rest.length; i++) {
    const before = rest.find((e) => e.target === chain[0]);
    const after = rest.find((e) => e.source === chain[chain.length - 1]);
    if (before && !chain.includes(before.source)) chain.unshift(before.source);
    else if (after && !chain.includes(after.target)) chain.push(after.target);
    else return;
  }
  if (
    new Set([
      ...chain,
      ...leaves.map((e) => e.source),
      ...[...branches.values()].map((e) => e.target),
    ]).size !== graph.items.size
  )
    return;

  const natural = sizes.get(target)!;
  let best: ReturnType<typeof placeRows> | undefined;
  // Keep an odd number across the front so the original path never bends.
  const limit = Math.max(natural.width, natural.height);
  for (
    let span = 0;
    span * 2 <= leaves.length && inputExtent(span * 2 + 1) <= limit;
    span++
  ) {
    const remaining = leaves.slice(2 * span);
    const split = Math.ceil(remaining.length / 2);
    const rows = [
      [...leaves.slice(0, span), middle, ...leaves.slice(span, 2 * span)],
      remaining.slice(0, split),
      remaining.slice(split),
    ];
    if (rows[0].some((edge) => branches.has(edge.source))) continue;
    const trial = placeRows(rows, chain, branches, middle, sizes, viewport);
    if (
      !best ||
      trial.score < best.score ||
      (trial.score === best.score && trial.area < best.area)
    )
      best = trial;
  }
  if (!best) return;
  const { boxes, rows, padding } = best;
  const pinned = previous?.nodes.find((n) => n.id === anchor);
  if (pinned) alignPositions(boxes, anchor, { ...pinned.position, ...pinned.size });
  const routes = new Map<string, ProgressionEdge>();
  for (const [index, row] of [...rows, ...rest.map((e) => [e])].entries()) {
    if (!row.length) continue;
    const face = index === 1 ? "left" : index === 2 ? "right" : "up";
    const ordered = orderedInputs(row, boxes, face, face === "up" ? 0 : padding);
    if (!ordered) return;
    for (const edge of ordered) routes.set(edge.id, edge);
  }
  for (const edge of branches.values()) {
    const face = boxes.get(edge.source)!.x < boxes.get(target)!.x ? "right" : "left";
    const branch = orderedInputs([edge], boxes, face);
    if (!branch) return;
    routes.set(edge.id, branch[0]);
  }
  return {
    nodes: layoutNodes(graph, boxes),
    edges: edges.map((e) => routes.get(e.id)!),
  };
}

function placeRows(
  rows: ProgressionEdge[][],
  chain: string[],
  branches: Map<string, ProgressionEdge>,
  middle: ProgressionEdge,
  sizes: ReadonlyMap<string, CardSize>,
  viewport: CardSize,
) {
  const target = middle.target;
  const natural = sizes.get(target)!;
  const span = Math.floor(rows[0].length / 2);
  const split = rows[1].length;
  const boxes = new Map<string, Box>();
  const portWidth = Math.max(natural.width, inputExtent(span * 2 + 1));
  const receiver = {
    ...natural,
    width: portWidth,
    x: -portWidth / 2,
    y: 0,
    height: Math.max(natural.height, inputExtent(split)),
  };
  boxes.set(target, receiver);
  const gap = inputGap(rows[0].length);
  const pivot = sizes.get(middle.source)!;
  let start = -gap - pivot.height;
  let end = receiver.height;
  boxes.set(middle.source, { ...pivot, x: -pivot.width / 2, y: start });
  for (const id of chain.slice(0, chain.indexOf(middle.source)).reverse()) {
    const size = sizes.get(id)!;
    start -= 36 + size.height;
    boxes.set(id, { ...size, x: -size.width / 2, y: start });
  }
  for (const id of chain.slice(chain.indexOf(target) + 1)) {
    const size = sizes.get(id)!;
    boxes.set(id, { ...size, x: -size.width / 2, y: end + 36 });
    end += 36 + size.height;
  }
  for (const sign of [-1, 1]) {
    let reach = pivot.width / 2;
    for (let k = 1; k <= span; k++) {
      const { source } = rows[0][span + sign * k];
      const size = sizes.get(source)!;
      reach += cardGap + size.width;
      boxes.set(source, {
        ...size,
        x: sign * reach - (sign > 0 ? size.width : 0),
        y: -gap - size.height,
      });
    }
  }
  const halfWidth = Math.max(
    ...[...boxes.values()].map((b) => Math.max(-b.x, b.x + b.width)),
  );
  const padding = halfWidth - receiver.width / 2;
  for (const [index, row] of rows.slice(1).entries()) {
    const depth = (source: string) => {
      const branch = branches.get(source);
      return Math.max(
        sizes.get(source)!.height,
        branch ? sizes.get(branch.target)!.height : 0,
      );
    };
    const length = row.reduce((n, e) => n + depth(e.source) + cardGap, -cardGap);
    let y =
      length > end - start
        ? (start + end - length) / 2
        : Math.max(start, Math.min((receiver.height - length) / 2, end - length));
    const x = halfWidth + inputGap(row.length, false);
    for (const { source } of row) {
      const size = sizes.get(source)!;
      const center = y + depth(source) / 2;
      boxes.set(source, {
        ...size,
        x: index ? x : -x - size.width,
        y: center - size.height / 2,
      });
      const branch = branches.get(source);
      if (branch) {
        const next = sizes.get(branch.target)!;
        const outward = x + size.width + 36;
        boxes.set(branch.target, {
          ...next,
          x: index ? outward : -outward - next.width,
          y: center - next.height / 2,
        });
      }
      y += depth(source) + cardGap;
    }
  }
  const all = [...boxes.values()];
  const width =
    Math.max(...all.map((b) => b.x + b.width)) - Math.min(...all.map((b) => b.x));
  const height =
    Math.max(...all.map((b) => b.y + b.height)) - Math.min(...all.map((b) => b.y));
  // Prefer a natural-sized target once the complete drawing fits.
  const score = Math.max(
    1,
    width / Math.max(1, viewport.width - 24),
    height / Math.max(1, viewport.height - 24),
  );
  const area = receiver.width * receiver.height;

  return { boxes, rows, padding, score, area };
}
