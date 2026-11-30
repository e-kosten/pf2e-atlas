import { describe, expect, it, vi } from "vitest";
import { repairProgressionConnectors } from "./progressionGraphConnectorRepair";
import type { GraphLayout, ProgressionEdge } from "./progressionGraphLayout";

const routeLibavoidCandidates = vi.hoisted(() => vi.fn());
vi.mock("./progressionGraphLibavoid", () => ({ routeLibavoidCandidates }));

function route(id: string, points: [number, number][]): ProgressionEdge {
  return {
    id,
    source: id + "-from",
    target: id + "-to",
    arrow: true,
    alternative: false,
    ariaLabel: id,
    sourceHandle: "down",
    targetHandle: "up",
    data: { route: points.map(([x, y]) => ({ x, y })) },
  };
}

const aBlocked = route("a", [
  [20, 40],
  [20, 200],
]);
const bBlocked = route("b", [
  [140, 40],
  [140, 200],
]);
const aDetour = route("a", [
  [20, 40],
  [20, 60],
  [80, 60],
  [80, 160],
  [20, 160],
  [20, 200],
]);
const bDetour = route("b", [
  [140, 40],
  [140, 60],
  [190, 60],
  [190, 160],
  [140, 160],
  [140, 200],
]);

const bShared = route("b", [
  [140, 40],
  [140, 65],
  [80.25, 65],
  [80.25, 155],
  [140, 155],
  [140, 200],
]);

function fixture(edges: ProgressionEdge[]): GraphLayout {
  const nodes = [
    { id: "a-from", x: 0, y: 0 },
    { id: "b-from", x: 120, y: 0 },
    { id: "obstacle-a", x: 0, y: 80 },
    { id: "obstacle-b", x: 120, y: 80 },
    { id: "a-to", x: 0, y: 200 },
    { id: "b-to", x: 120, y: 200 },
  ].map(({ id, x, y }) => ({
    id,
    data: { kind: "record" as const, label: id },
    ariaLabel: id,
    position: { x, y },
    size: { width: 40, height: 40 },
  }));
  return { nodes, edges };
}

describe("Targeted progression connector repair", () => {
  it("keeps the exact layout without loading alternatives when the paths are clear", async () => {
    routeLibavoidCandidates.mockReset();
    const layout = fixture([aDetour, bDetour]);
    const result = await repairProgressionConnectors(layout);
    expect(result).toBe(layout);
    expect(routeLibavoidCandidates).not.toHaveBeenCalled();
  });

  it("replaces the obstructed connector and retains the healthy route and card positions", async () => {
    routeLibavoidCandidates.mockReset();
    routeLibavoidCandidates.mockResolvedValueOnce([aDetour]);
    const layout = fixture([aBlocked, bDetour]);
    const result = await repairProgressionConnectors(layout);
    expect(result?.nodes).toBe(layout.nodes);
    expect(result?.edges[0]).toBe(aDetour);
    expect(result?.edges[1]).toBe(bDetour);
  });

  it("repairs a short arrow approach after the X6 trim and corner radius", async () => {
    routeLibavoidCandidates.mockReset();
    routeLibavoidCandidates.mockResolvedValueOnce([aDetour]);
    const short = route("a", [
      [20, 40],
      [20, 60],
      [80, 60],
      [80, 186],
      [20, 186],
      [20, 200],
    ]);
    const result = await repairProgressionConnectors(fixture([short, bDetour]));
    expect(result?.edges[0]).toBe(aDetour);
  });

  it("repairs a rounded stroke that enters a card between clear orthogonal legs", async () => {
    routeLibavoidCandidates.mockReset();
    const before = {
      ...route("a", [
        [40, 40],
        [40, 90],
        [110, 90],
      ]),
      targetHandle: "left" as const,
    };
    const after = {
      ...route("a", [
        [40, 40],
        [40, 60],
        [34, 60],
        [34, 115],
        [90, 115],
        [90, 90],
        [110, 90],
      ]),
      targetHandle: "left" as const,
    };
    routeLibavoidCandidates.mockResolvedValueOnce([after]);
    const layout = fixture([before]);
    layout.nodes = layout.nodes.filter(({ id }) =>
      ["a-from", "a-to", "obstacle-a"].includes(id),
    );
    layout.nodes.find(({ id }) => id === "a-from")!.position = { x: 20, y: 0 };
    layout.nodes.find(({ id }) => id === "a-to")!.position = { x: 110, y: 70 };
    const obstacle = layout.nodes.find(({ id }) => id === "obstacle-a")!;
    obstacle.position = { x: 40.5, y: 80 };
    obstacle.size = { width: 40, height: 9.5 };
    const result = await repairProgressionConnectors(layout);
    expect(result?.edges[0]).toBe(after);
  });

  it("keeps the healthy connector when moving one side clears the shared track", async () => {
    routeLibavoidCandidates.mockReset();
    routeLibavoidCandidates.mockResolvedValueOnce([bDetour]);
    const layout = fixture([aDetour, bShared]);
    const result = await repairProgressionConnectors(layout);
    expect(result?.edges[0]).toBe(aDetour);
    expect(result?.edges[1]).toBe(bDetour);
  });

  it("rejects repairs that share a track from distinct inputs", async () => {
    routeLibavoidCandidates.mockReset();
    routeLibavoidCandidates.mockResolvedValueOnce([aDetour, bShared]);
    const layout = fixture([aBlocked, bBlocked]);
    const result = await repairProgressionConnectors(layout);
    expect(result).toBeUndefined();
  });

  it("rejects a blocked path when the repair router cannot load", async () => {
    routeLibavoidCandidates.mockReset();
    routeLibavoidCandidates.mockRejectedValueOnce(new Error("WASM unavailable"));
    const layout = fixture([aBlocked]);
    const result = await repairProgressionConnectors(layout);
    expect(result).toBeUndefined();
  });
});
