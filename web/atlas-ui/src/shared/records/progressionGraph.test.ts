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
  canvasProgression,
  collapseGraphBranch,
  hideOtherBranches,
  recordId,
  scanGraphBranch,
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
  it("keeps a shared dependent when another open branch still supplies its expression", () => {
    const branch = dependentWithSharedPrerequisites();
    const upstream = requirement("near", "/earlier");
    const root = { ...overview([branch]), prerequisites: [upstream] };
    const graph = startGraph(root, "Root");
    const another = dependent("another");
    another.requirements = [requirement("near", "/root")];
    const expanded = scanGraphBranch(graph, "record:near", "down", () =>
      overview([
        { ...branch, witnesses: [{ path: "/near", alternative: false }] },
        another,
      ]),
    );
    if (!("graph" in expanded)) throw new Error("Expected a confirmed branch");
    expect(expanded.added).toBe(1);
    // Collapsing root's reverse branch would change nothing while near supplies it.
    expect(collapseGraphBranch(expanded.graph, "record:root", "down")).toBeUndefined();
    const remaining = collapseGraphBranch(expanded.graph, "record:near", "down");
    expect(remaining?.items.has("record:branch")).toBe(true);
    expect(remaining?.items.has("record:another")).toBe(false);
  });

  it("rebuilds pruned branches from the first cached page after retaining a scattered subset", () => {
    const root = overview([
      dependent("near"),
      dependentWithSharedPrerequisites(),
      dependent("other"),
    ]);
    const graph = startGraph(root, "Root");
    const hidden = hideOtherBranches(graph, "record:root");
    expect(hidden?.items.has("record:branch")).toBe(false);
    expect(hidden?.items.has("record:near")).toBe(true);
    expect(hidden?.items.has("record:other")).toBe(true);
    if (!hidden) throw new Error("Expected the graph to be narrowed");
    const expanded = scanGraphBranch(hidden, "record:root", "down", () => root);
    expect(expanded).toMatchObject({ added: 1 });
    if (!("graph" in expanded)) throw new Error("Expected a confirmed branch");
    expect(expanded.graph.items.has("record:branch")).toBe(true);
    expect(collapseGraphBranch(expanded.graph, "record:root", "down")?.items.size).toBe(
      1,
    );
  });

  it("drops a detached cycle when the branch connecting it to the anchor collapses", () => {
    const graph = startGraph(overview([dependentWithSharedPrerequisites()]), "Root");
    const opened = scanGraphBranch(graph, "record:near", "up", () => ({
      ...overview(),
      prerequisites: [requirement("branch", "/branch")],
    }));
    if (!("graph" in opened)) throw new Error("Expected a confirmed branch");
    expect(opened.added).toBe(1);
    const collapsed = collapseGraphBranch(opened.graph, "record:root", "down");
    expect([...(collapsed?.items.keys() ?? [])]).toEqual(["record:root"]);
    expect(collapsed?.prerequisites.size).toBe(0);
  });

  it("checks past duplicates and invalid witnesses for a visible relationship to an existing card", () => {
    const malformed = dependent("skipped");
    malformed.witnesses = [{ path: "/different", alternative: false }];
    const root = overview(["a", "b", "c", "b"].map(dependent).concat(malformed));
    root.required_by.next_offset = 5;
    root.prerequisites = [requirement("elsewhere", "/earlier")];
    const graph = startGraph(root, "Root");
    expect(
      scanGraphBranch(graph, "record:root", "down", (offset) =>
        offset == null ? root : undefined,
      ),
    ).toEqual({
      offset: 5,
    });
    const branch = scanGraphBranch(graph, "record:root", "down", (offset) =>
      offset === 5 ? overview([dependent("elsewhere")]) : root,
    );
    expect(branch).toMatchObject({ added: 1 });
    if (!("graph" in branch)) throw new Error("Expected a confirmed branch");
    expect(branch.graph.items.size).toBe(graph.items.size);
    expect([...branch.graph.relations.values()]).toContainEqual(
      expect.objectContaining({ source: "record:root", target: "record:elsewhere" }),
    );
    expect(
      scanGraphBranch(branch.graph, "record:root", "down", () =>
        overview([dependent("elsewhere")]),
      ),
    ).toMatchObject({ added: 0 });
  });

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
    const next = scanGraphBranch(graph, "record:root", "down", () => root);
    expect(next).toMatchObject({ added: 2 });
    if (!("graph" in next)) throw new Error("Expected a confirmed branch");
    expect(next.graph.items.has("record:d")).toBe(true);
    expect(
      scanGraphBranch(next.graph, "record:root", "down", () => root),
    ).toMatchObject({ added: 0 });
    const links = [...next.graph.relations.values()];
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

  it("collapses an ALL made redundant by a visible chain and keeps the source requirements", () => {
    const graph = sharedPrerequisites();
    const join = JSON.stringify(["record:branch", "/all"]);
    expect(canvasProgression(graph).items.has(join)).toBe(true);

    addRequirements(graph, "record:near", [requirement("root", "/medic")]);
    const canvas = canvasProgression(graph);

    expect(canvas.items.has(join)).toBe(false);
    expect([...canvas.relations.values()]).toEqual([
      expect.objectContaining({ source: "record:near", target: "record:branch" }),
      expect.objectContaining({ source: "record:root", target: "record:near" }),
    ]);
    expect(graph.items.has(join)).toBe(true);
    expect(
      [...graph.relations.values()].filter(({ target }) => target === join),
    ).toHaveLength(2);
  });

  it("keeps an explicit requirement when the other input reaches it through an alternative", () => {
    const graph = sharedPrerequisites();
    addRequirements(graph, "record:near", [
      { kind: "any_of", label: "Any of", path: "/any", depth: 0 },
      requirement("root", "/medic", 1),
      requirement("other", "/other", 1),
    ]);
    expect(canvasProgression(graph).relations).toEqual(graph.relations);
  });

  it("keeps both inputs when the prerequisites refer to each other", () => {
    const cyclic = startGraph(
      {
        ...overview([dependentWithSharedPrerequisites()]),
        prerequisites: [requirement("near", "/near")],
      },
      "Root",
    );
    addRequirements(cyclic, "record:near", [requirement("root", "/medic")]);

    expect(canvasProgression(cyclic).relations).toEqual(cyclic.relations);
  });

  it("retains a prerequisite shared by records in a cycle", () => {
    const cyclic = sharedPrerequisites();
    addRequirements(cyclic, "record:near", [
      { kind: "all_of", label: "All of", path: "/all", depth: 0 },
      requirement("root", "/root", 1),
      requirement("branch", "/branch", 1),
    ]);

    expect(canvasProgression(cyclic).relations).toEqual(cyclic.relations);
  });
});

function sharedPrerequisites() {
  return startGraph(overview([dependentWithSharedPrerequisites()]), "Root");
}

function dependentWithSharedPrerequisites() {
  const branch = dependent("branch");
  branch.requirements = [
    { kind: "all_of", label: "All of", path: "/all", depth: 0 },
    requirement("root", "/root", 1),
    requirement("near", "/near", 1),
  ];
  return branch;
}

function placeObstacles(columns: number[]) {
  const graph = startGraph(overview(), "Root");
  const layout: GraphLayout = { nodes: [], edges: [] };
  const place = (name: string, x: number, y: number) => {
    const record = navigation(name);
    const id = recordId(record);
    const data = { kind: "record" as const, label: name, navigation: record };
    graph.items.set(id, data);
    layout.nodes.push({
      id,
      data,
      position: { x, y },
      ariaLabel: name,
      size: fixtureSize(data.kind),
    });
  };
  place("root", 0, 0);
  columns.forEach((x, index) => place(`obstacle-${index}`, x, 94));
  place("unrelated", 800, 800);
  return { graph, layout };
}

function addBranch(graph: GraphModel) {
  const next = structuredClone(graph);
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

function fixtureSize(kind: string) {
  return kind === "all_of" || kind === "any_of"
    ? { width: 58, height: 26 }
    : { width: 158, height: 58 };
}

function fixtureLayout(graph: GraphModel, previous: GraphLayout, anchor?: string) {
  return layoutProgression(
    graph,
    new Map([...graph.items].map(([id, item]) => [id, fixtureSize(item.kind)])),
    previous,
    anchor,
  );
}

describe("Progression graph layout", () => {
  it("keeps the expanded card centered when its dimensions change", async () => {
    const { graph, layout } = placeObstacles([0]);
    const sizes = new Map(layout.nodes.map(({ id, size }) => [id, size]));
    const size = { width: 178, height: 66 };
    sizes.set("record:root", size);
    sizes.set("record:new", { width: 128, height: 36 });
    const result = await layoutProgression(
      addBranch(graph),
      sizes,
      layout,
      "record:root",
    );
    expect(result.nodes.find(({ id }) => id === "record:root")).toMatchObject({
      position: { x: -10, y: -4 },
      size,
    });
    expect(coordinates(result)["record:unrelated"]).toEqual({ x: 800, y: 800 });
  });

  it("keeps detouring and direct inputs separate at a shared join", async () => {
    const graph = sharedPrerequisites();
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
        size: fixtureSize(data.kind),
        position: positions.get(id)!,
        ariaLabel: data.label,
      })),
      edges: [],
    };
    const { edges } = await fixtureLayout(graph, previous);
    const detour = edges.find(
      ({ source, target }) => source === "record:root" && target === join,
    );
    const direct = edges.find(
      ({ source, target }) => source === "record:near" && target === join,
    );
    expect(detour?.targetHandle).toBe("up");
    expect(direct?.targetHandle).toBe("up");
    expect(detour?.data?.route?.slice(-1)[0].x).toBeLessThan(
      direct?.data?.route?.slice(-1)[0].x ?? Number.NaN,
    );
  });

  it("uses nearby open space while keeping established positions", async () => {
    const { graph, layout } = placeObstacles([-240]);
    const result = coordinates(
      await fixtureLayout(addBranch(graph), layout, "record:root"),
    );
    expect(result).toMatchObject(coordinates(layout));
    expect(result["record:new"].x).toBe(0);
  });

  it("moves a local obstruction while preserving the anchor and unrelated geometry", async () => {
    const { graph, layout } = placeObstacles([0]);
    const result = coordinates(
      await fixtureLayout(addBranch(graph), layout, "record:root"),
    );
    expect(result["record:root"]).toEqual({ x: 0, y: 0 });
    expect(result["record:unrelated"]).toEqual({ x: 800, y: 800 });
    expect(result["record:new"].x).toBe(0);
    expect(result["record:obstacle-0"].x).not.toBe(0);
  });

  it("uses outward space when a bounded local rearrangement cannot fit", async () => {
    const { graph, layout } = placeObstacles([-180, 0, 180]);
    const result = coordinates(
      await fixtureLayout(addBranch(graph), layout, "record:root"),
    );
    expect(result).toMatchObject(coordinates(layout));
    expect(Math.abs(result["record:new"].x)).toBeGreaterThan(330);
  });
});
