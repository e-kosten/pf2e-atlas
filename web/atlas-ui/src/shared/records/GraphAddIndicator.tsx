import type { useProgressionGraph } from "./progressionGraphSession";
import type { GraphDirection } from "./progressionGraphModel";
import "./graphAddIndicator.css";

type Graph = Pick<ReturnType<typeof useProgressionGraph>, "branches" | "frame">;

export function graphAddDirections(graph: Graph, id: string) {
  function available(direction: GraphDirection) {
    const state = graph.branches.get(id)?.get(direction);
    return state?.status === "ready" || state?.status === "inspect";
  }
  return { upstream: available("up"), downstream: available("down") };
}

type Directions = ReturnType<typeof graphAddDirections>;

export function graphAddDescription({ upstream, downstream }: Directions) {
  if (upstream && downstream) return "Add upstream or downstream connections";
  if (upstream) return "Add upstream connections";
  if (downstream) return "Add downstream connections";
  return "Check available connections";
}

// One hit target. The two chevrons follow the same axis as the drawing.
// Keep the central plus stable while the first branch responses arrive.
export function GraphAddIndicator({
  upstream,
  downstream,
  vertical,
}: Directions & { vertical: boolean }) {
  return (
    <svg
      width="34"
      height="34"
      viewBox="0 0 34 34"
      aria-hidden="true"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="M12 17h10M17 12v10" />
      <g transform={vertical ? "rotate(90 17 17)" : undefined}>
        {upstream && <path data-direction-hint="up" d="M6 13l-4 4 4 4" />}
        {downstream && <path data-direction-hint="down" d="M28 13l4 4-4 4" />}
      </g>
    </svg>
  );
}
