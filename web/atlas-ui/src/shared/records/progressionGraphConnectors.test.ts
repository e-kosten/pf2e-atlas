import { describe, expect, it } from "vitest";
import {
  connectorConflict,
  progressionConnectorsAreClear,
} from "./progressionGraphConnectors";
import type { GraphLayout, ProgressionEdge } from "./progressionGraphLayout";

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

describe("Progression connector clearance", () => {
  it("rejects invalid geometry even when a disconnected card has no connectors", () => {
    const layout = fixture([]);
    layout.nodes[0].position.x = Number.NaN;
    expect(progressionConnectorsAreClear(layout)).toBe(false);
    layout.nodes[0].position.x = 110;
    expect(progressionConnectorsAreClear(layout)).toBe(false);
  });

  it("accepts disjoint paths that go around unrelated cards", () => {
    expect(progressionConnectorsAreClear(fixture([aDetour, bDetour]))).toBe(true);
  });

  it.each([
    {
      endpoint: "source",
      edge: route("a", [
        [20, 41],
        [20, 60],
        [80, 60],
        [80, 170],
        [20, 170],
        [20, 200],
      ]),
    },
    {
      endpoint: "target",
      edge: route("a", [
        [20, 40],
        [20, 60],
        [80, 60],
        [80, 195],
        [40, 195],
      ]),
    },
  ])("rejects a disconnected $endpoint even on a clear path", ({ edge }) => {
    expect(connectorConflict(fixture([edge]))).toEqual({
      reason: "detached endpoint",
      edges: ["a"],
    });
  });

  it("rejects paths that cross unrelated cards", () => {
    expect(connectorConflict(fixture([aBlocked, bDetour]))).toEqual({
      reason: "card",
      edges: ["a"],
    });
  });

  it("rejects a short arrow approach after X6 trims and rounds the path", () => {
    const short = route("a", [
      [20, 40],
      [20, 60],
      [80, 60],
      [80, 186],
      [20, 186],
      [20, 200],
    ]);
    expect(connectorConflict(fixture([short, bDetour]))).toEqual({
      reason: "short approach",
      edges: ["a"],
    });
  });

  it("rejects a rounded stroke that enters a card between clear orthogonal legs", () => {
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
    const layout = fixture([before]);
    layout.nodes = layout.nodes.filter(({ id }) =>
      ["a-from", "a-to", "obstacle-a"].includes(id),
    );
    layout.nodes.find(({ id }) => id === "a-from")!.position = { x: 20, y: 0 };
    layout.nodes.find(({ id }) => id === "a-to")!.position = { x: 110, y: 70 };
    const obstacle = layout.nodes.find(({ id }) => id === "obstacle-a")!;
    obstacle.position = { x: 40.5, y: 80 };
    obstacle.size = { width: 40, height: 9.5 };
    expect(progressionConnectorsAreClear(layout)).toBe(false);
    expect(progressionConnectorsAreClear({ ...layout, edges: [after] })).toBe(true);
  });

  it("rejects overlapping tracks from distinct inputs", () => {
    expect(connectorConflict(fixture([aDetour, bShared]))).toEqual({
      reason: "shared track",
      edges: expect.arrayContaining(["a", "b"]),
    });
  });
});
