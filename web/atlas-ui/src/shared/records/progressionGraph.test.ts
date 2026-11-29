import { describe, expect, it } from "vitest";
import type {
  ProgressionEntryView,
  ProgressionRequirementView,
  ProgressionView,
  RecordNavigationView,
} from "../../generated/atlas";
import { layoutProgression, type GraphLayout } from "./progressionGraphLayout";
import {
  addRequirements,
  canRevealDependents,
  copyGraph,
  recordId,
  revealDependents,
  startGraph,
  type GraphModel,
} from "./progressionGraphModel";

function navigation(record_key: string): RecordNavigationView {
  return {
    record_key,
    embedded_path: [],
    field: null,
    passage: null,
    source_fingerprint: null,
  };
}

function requirement(
  record: string,
  path: string,
  depth = 0,
): ProgressionRequirementView {
  return { kind: "record", label: record, navigation: navigation(record), path, depth };
}

function overview(required: ProgressionEntryView[] = []): ProgressionView {
  return {
    selection: navigation("root"),
    artifact_generation: "test",
    prerequisites: [],
    required_by: { entries: required },
    ancestry_feat_pools: [],
    available_through: { entries: [] },
    pool: { entries: [] },
  };
}

function dependent(record: string): ProgressionEntryView {
  return {
    navigation: navigation(record),
    title: record,
    has_related_progression: false,
    requirements: [requirement("root", "/root")],
    witnesses: [{ path: "/root", alternative: false }],
  };
}

describe("Progression graph relationships", () => {
  it("keeps the exact reverse witness inside ANY and shows the other requirement", () => {
    const branch = dependent("branch");
    branch.requirements = [
      { kind: "all_of", label: "All of", path: "/all", depth: 0 },
      { kind: "any_of", label: "Any of", path: "/any", depth: 1 },
      requirement("root", "/root", 2),
      requirement("alternative", "/alternative", 2),
      requirement("other", "/other", 1),
    ];
    branch.witnesses = [{ path: "/root", alternative: true }];
    const graph = startGraph(overview([branch]), "Root");
    const all = JSON.stringify(["record:branch", "/all"]);
    const any = JSON.stringify(["record:branch", "/any"]);
    expect([...graph.relations.values()]).toEqual(
      expect.arrayContaining([
        expect.objectContaining({
          source: "record:root",
          target: any,
          alternative: true,
        }),
        expect.objectContaining({
          source: "record:alternative",
          target: any,
          alternative: true,
        }),
        expect.objectContaining({ source: any, target: all, alternative: false }),
        expect.objectContaining({
          source: "record:other",
          target: all,
          alternative: false,
        }),
        expect.objectContaining({
          source: all,
          target: "record:branch",
          alternative: false,
        }),
      ]),
    );
    expect([...graph.relations.values()]).toHaveLength(5);
  });

  it("consumes held dependents in batches and shares a card across references", () => {
    const root = overview(["a", "b", "c", "d", "e"].map(dependent));
    root.prerequisites = [requirement("e", "/earlier")];
    const graph = startGraph(root, "Root");
    expect(graph.items.has("record:d")).toBe(false);
    expect(canRevealDependents(graph.dependents.get("record:root"))).toBe(true);
    revealDependents(graph, "record:root");
    expect(graph.items.has("record:d")).toBe(true);
    expect(canRevealDependents(graph.dependents.get("record:root"))).toBe(false);
    const links = [...graph.relations.values()];
    expect(
      links.some(
        ({ source, target }) => source === "record:e" && target === "record:root",
      ),
    ).toBe(true);
    expect(
      links.some(
        ({ source, target }) => source === "record:root" && target === "record:e",
      ),
    ).toBe(true);
  });
});

function placeObstacles(columns: number[]) {
  const graph = startGraph(overview(), "Root");
  const layout: GraphLayout = { nodes: [], edges: [] };
  const place = (name: string, x: number, y: number) => {
    const record = navigation(name);
    const id = recordId(record);
    const data = { kind: "record" as const, label: name, navigation: record };
    graph.items.set(id, data);
    layout.nodes.push({ id, type: "progression", data, position: { x, y } });
  };
  place("root", 0, 0);
  columns.forEach((x, index) => place(`obstacle-${index}`, x, 94));
  place("unrelated", 800, 800);
  return { graph, layout };
}

function addBranch(graph: GraphModel) {
  const next = copyGraph(graph);
  next.items.set("record:new", {
    kind: "record",
    label: "New",
    navigation: navigation("new"),
  });
  addRequirements(next, "record:new", [requirement("root", "/root")]);
  return next;
}

function coordinates(layout: GraphLayout) {
  return Object.fromEntries(layout.nodes.map(({ id, position }) => [id, position]));
}

describe("Progression graph layout", () => {
  it("keeps detouring and direct inputs separate at a shared join", async () => {
    const branch = dependent("branch");
    branch.requirements = [
      { kind: "all_of", label: "All of", path: "/all", depth: 0 },
      requirement("root", "/root", 1),
      requirement("near", "/near", 1),
    ];
    const graph = startGraph(overview([dependent("near"), branch]), "Root");
    const join = JSON.stringify(["record:branch", "/all"]);
    const positions = new Map([
      ["record:root", { x: 52, y: 168 }],
      ["record:near", { x: 12, y: 262 }],
      [join, { x: -8, y: 356 }],
      ["record:branch", { x: -158, y: 418 }],
    ]);
    const previous: GraphLayout = {
      nodes: [...graph.items].map(([id, data]) => ({
        id,
        data,
        type: "progression",
        position: positions.get(id)!,
      })),
      edges: [],
    };
    const { edges } = await layoutProgression(graph, previous);
    const detour = edges.find(
      ({ source, target }) => source === "record:root" && target === join,
    );
    const direct = edges.find(
      ({ source, target }) => source === "record:near" && target === join,
    );
    expect(detour?.targetHandle).toBe("up");
    expect(direct?.targetHandle).toBe("up");
    expect(detour!.data!.route!.at(-1)!.x).toBeLessThan(direct!.data!.route!.at(-1)!.x);
  });

  it("uses nearby open space while keeping established positions", async () => {
    const { graph, layout } = placeObstacles([-240]);
    const result = coordinates(
      await layoutProgression(addBranch(graph), layout, "record:root"),
    );
    expect(result).toMatchObject(coordinates(layout));
    expect(result["record:new"].x).toBe(0);
  });

  it("moves a local obstruction while preserving the anchor and unrelated geometry", async () => {
    const { graph, layout } = placeObstacles([0]);
    const result = coordinates(
      await layoutProgression(addBranch(graph), layout, "record:root"),
    );
    expect(result["record:root"]).toEqual({ x: 0, y: 0 });
    expect(result["record:unrelated"]).toEqual({ x: 800, y: 800 });
    expect(result["record:new"].x).toBe(0);
    expect(result["record:obstacle-0"].x).not.toBe(0);
  });

  it("uses outward space when a bounded local rearrangement cannot fit", async () => {
    const { graph, layout } = placeObstacles([-180, 0, 180]);
    const result = coordinates(
      await layoutProgression(addBranch(graph), layout, "record:root"),
    );
    expect(result).toMatchObject(coordinates(layout));
    expect(Math.abs(result["record:new"].x)).toBeGreaterThan(330);
  });
});
