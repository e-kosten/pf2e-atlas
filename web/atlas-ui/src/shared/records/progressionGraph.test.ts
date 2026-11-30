import { describe, expect, it } from "vitest";
import type {
  ProgressionEntryView,
  ProgressionRequirementView,
  ProgressionView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  layoutProgression,
  type GraphLayout,
  type LayoutIntent,
} from "./progressionGraphLayout";
import {
  branchAdditions,
  canvasProgression,
  collapseGraphBranch,
  expandGraphBranch,
  graphContents,
  hideOtherBranches,
  recordId,
  startGraph,
  type GraphContents,
  type GraphDirection,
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

function expand(
  graph: GraphModel,
  record: string,
  direction: GraphDirection,
  ...pages: ProgressionView[]
) {
  const item = graphContents(graph).items.get(`record:${record}`)!;
  const next = expandGraphBranch(graph, item, direction, pages);
  if (!next) throw new Error(`Expected ${record} to expand ${direction}`);
  return next;
}

function collapse(graph: GraphModel, record: string, direction: GraphDirection) {
  const contents = graphContents(graph);
  return collapseGraphBranch(
    graph,
    `record:${record}`,
    direction,
    contents,
    canvasProgression(contents),
  );
}

function hide(graph: GraphModel, record: string) {
  const contents = graphContents(graph);
  const result = hideOtherBranches(
    graph,
    `record:${record}`,
    contents,
    canvasProgression(contents),
  );
  if (!result) throw new Error(`Expected to hide other branches around ${record}`);
  return result;
}

function withDependents(view: ProgressionView) {
  return expand(startGraph(view, "Root"), "root", "down", view);
}

describe("Progression graph relationships", () => {
  it("preserves whole prerequisites for a dependent connected through another open path", () => {
    const branch = dependentWithSharedPrerequisites();
    const source = withDependents(overview([branch, dependent("near")]));
    const another = dependent("another");
    another.requirements = [requirement("near", "/root")];
    const expanded = expand(
      source,
      "near",
      "down",
      overview([
        { ...branch, witnesses: [{ path: "/near", alternative: false }] },
        another,
      ]),
    );
    const remaining = collapse(expanded, "near", "down")!;
    expect(graphContents(remaining).items.has("record:branch")).toBe(true);
    expect(remaining.requirements.get("record:branch")).toEqual(branch.requirements);
    expect(graphContents(remaining).items.has("record:another")).toBe(false);
    expect(collapse(remaining, "near", "down")).toBeUndefined();
  });

  it("rebuilds hidden dependents from the cached page without duplicating visible records", () => {
    const root = overview([
      dependent("near"),
      dependentWithSharedPrerequisites(),
      dependent("other"),
    ]);
    const hidden = hide(withDependents(root), "root");
    expect([...graphContents(hidden).items.keys()].sort()).toEqual([
      "record:near",
      "record:other",
      "record:root",
    ]);
    const expanded = expand(hidden, "root", "down", root);
    expect(graphContents(expanded).items.has("record:branch")).toBe(true);
    expect(graphContents(collapse(expanded, "root", "down")!).items.size).toBe(1);
  });

  it("removes a former Hide focus when it is connected only through the collapsed side", () => {
    const root = overview([dependent("doctor"), dependent("another")]);
    root.prerequisites = [requirement("earlier", "/earlier")];
    const focused = hide(withDependents(root), "doctor");
    const reopened = expand(focused, "root", "down", root);
    const collapsed = collapse(reopened, "root", "down")!;
    expect([...graphContents(collapsed).items.keys()]).toEqual(["record:root"]);
    const doctor = collapse(focused, "doctor", "up")!;
    expect([...graphContents(doctor).items.keys()]).toEqual(["record:doctor"]);
  });

  it("drops a detached cycle when the branch connecting it to the selection collapses", () => {
    const source = withDependents(overview([dependentWithSharedPrerequisites()]));
    const opened = expand(source, "near", "up", {
      ...overview(),
      prerequisites: [requirement("branch", "/branch")],
    });
    const collapsed = collapse(opened, "root", "down")!;
    expect([...graphContents(collapsed).items.keys()]).toEqual(["record:root"]);
    expect(collapsed.requirements.size).toBe(0);
  });

  it("rejects invalid witnesses and adds a valid relationship to an existing card", () => {
    const malformed = dependent("skipped");
    malformed.witnesses = [{ path: "/different", alternative: false }];
    const first = overview(["a", "b"].map(dependent));
    first.prerequisites = [requirement("elsewhere", "/earlier")];
    const graph = withDependents(first);
    const root = graphContents(graph).items.get("record:root")!;
    const duplicates = overview(["a", "b", "a"].map(dependent).concat(malformed));
    const following = overview([dependent("elsewhere")]);
    expect([...branchAdditions(graph, root, "down", duplicates)]).toEqual([]);
    const expanded = expand(graph, "root", "down", duplicates, following);
    expect(graphContents(expanded).items.size).toBe(graphContents(graph).items.size);
    expect([...graphContents(expanded).relations.values()]).toContainEqual(
      expect.objectContaining({ source: "record:root", target: "record:elsewhere" }),
    );
    expect(expandGraphBranch(expanded, root, "down", [following])).toBeUndefined();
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
    const graph = graphContents(withDependents(overview([branch])));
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

  it("starts with prerequisites only and adds a complete direction across pages", () => {
    const first = overview(["a", "b", "c"].map(dependent));
    const second = overview(["b", "d", "e"].map(dependent));
    first.prerequisites = [requirement("e", "/earlier")];
    const initial = startGraph(first, "Root");
    expect([...graphContents(initial).items.keys()]).toEqual([
      "record:root",
      "record:e",
    ]);
    const expanded = expand(initial, "root", "down", first, second);
    const { items, relations } = graphContents(expanded);
    expect([...items.keys()].sort()).toEqual(
      ["a", "b", "c", "d", "e", "root"].map((id) => `record:${id}`),
    );
    expect(
      [...relations.values()].filter(({ source }) => source === "record:root"),
    ).toHaveLength(5);
  });

  it("collapses an ALL made redundant by a visible chain and keeps the source requirements", () => {
    const source = sharedPrerequisites();
    const join = JSON.stringify(["record:branch", "/all"]);
    expect(canvasProgression(graphContents(source)).items.has(join)).toBe(true);
    const graph = graphContents(openNear(source, [requirement("root", "/medic")]));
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
    const graph = graphContents(
      openNear(sharedPrerequisites(), [
        { kind: "any_of", label: "Any of", path: "/any", depth: 0 },
        requirement("root", "/medic", 1),
        requirement("other", "/other", 1),
      ]),
    );
    expect(canvasProgression(graph).relations).toEqual(graph.relations);
  });

  it("keeps both inputs when the prerequisites refer to each other", () => {
    const source = withDependents({
      ...overview([dependentWithSharedPrerequisites()]),
      prerequisites: [requirement("near", "/near")],
    });
    const graph = graphContents(openNear(source, [requirement("root", "/medic")]));
    expect(canvasProgression(graph).relations).toEqual(graph.relations);
  });

  it("retains a prerequisite shared by records in a cycle", () => {
    const graph = graphContents(
      openNear(sharedPrerequisites(), [
        { kind: "all_of", label: "All of", path: "/all", depth: 0 },
        requirement("root", "/root", 1),
        requirement("branch", "/branch", 1),
      ]),
    );
    expect(canvasProgression(graph).relations).toEqual(graph.relations);
  });
});

function sharedPrerequisites() {
  return withDependents(overview([dependentWithSharedPrerequisites()]));
}

function openNear(graph: GraphModel, prerequisites: ProgressionRequirementView[]) {
  return expand(graph, "near", "up", { ...overview(), prerequisites });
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

function placeObstacles(columns: number[], blockAbove = false) {
  const graph = graphContents(startGraph(overview(), "Root"));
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
  if (blockAbove) place("above", 0, -78);
  place("unrelated", 800, 800);
  return { graph, layout };
}

function addBranch(graph: GraphContents) {
  const next = structuredClone(graph);
  next.items.set("record:new", {
    kind: "record",
    label: "New",
    navigation: navigation("new"),
  });
  next.relations.set("root-to-new", {
    id: "root-to-new",
    source: "record:root",
    target: "record:new",
    alternative: false,
  });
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

function fixtureLayout(
  graph: GraphContents,
  previous: GraphLayout,
  anchor?: string,
  intent?: LayoutIntent,
) {
  return layoutProgression(
    graph,
    new Map([...graph.items].map(([id, item]) => [id, fixtureSize(item.kind)])),
    previous,
    anchor,
    intent,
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
    const graph = graphContents(sharedPrerequisites());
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

  it("tries a wider anchored reflow before spilling a new branch outward", async () => {
    const { graph, layout } = placeObstacles([-180, 0, 180]);
    const result = coordinates(
      await fixtureLayout(addBranch(graph), layout, "record:root"),
    );
    expect(result["record:root"]).toEqual({ x: 0, y: 0 });
    expect(result["record:unrelated"]).toEqual({ x: 800, y: 800 });
    expect(result["record:new"]).toEqual({ x: 0, y: 94 });
    expect(result["record:obstacle-1"]).not.toEqual({ x: 0, y: 94 });
  });

  it("uses outward space when neither the local nor the wider candidate fits", async () => {
    const { graph, layout } = placeObstacles([-180, 0, 180], true);
    const result = coordinates(
      await fixtureLayout(addBranch(graph), layout, "record:root"),
    );
    expect(result).toMatchObject(coordinates(layout));
    expect(Math.abs(result["record:new"].x)).toBeGreaterThan(330);
  });

  it.each(["collapse-up", "collapse-down", "hide"] as const)(
    "compacts the surviving neighborhood after %s and keeps the anchor fixed",
    async (action) => {
      const root = overview([
        dependentWithSharedPrerequisites(),
        dependent("down-only"),
      ]);
      root.prerequisites = [
        requirement("near", "/near"),
        requirement("up-only", "/up"),
      ];
      const graph = openNear(withDependents(root), [
        requirement("outside", "/outside"),
      ]);
      const before = canvasProgression(graphContents(graph));
      const previous: GraphLayout = {
        nodes: [...before.items].map(([id, data], index) => ({
          id,
          data,
          ariaLabel: data.label,
          size: fixtureSize(data.kind),
          position:
            id === "record:root"
              ? { x: 12, y: 30 }
              : { x: 290 * (index + 1), y: index % 2 ? 158 : -150 },
        })),
        edges: [],
      };
      const pruned =
        action === "hide"
          ? hide(graph, "root")
          : collapse(graph, "root", action === "collapse-up" ? "up" : "down")!;
      const survivors = canvasProgression(graphContents(pruned));
      const result = await fixtureLayout(survivors, previous, "record:root", "compact");
      const width = (nodes: GraphLayout["nodes"]) =>
        Math.max(...nodes.map(({ position, size }) => position.x + size.width)) -
        Math.min(...nodes.map(({ position }) => position.x));
      expect(coordinates(result)["record:root"]).toEqual({ x: 12, y: 30 });
      expect(width(result.nodes)).toBeLessThan(
        width(previous.nodes.filter(({ id }) => survivors.items.has(id))) - 96,
      );
      expect(result.nodes.map(({ id }) => id).sort()).toEqual(
        [...survivors.items.keys()].sort(),
      );
      expect(result.edges.map(({ id }) => id).sort()).toEqual(
        [...survivors.relations.keys()].sort(),
      );
      expect(pruned.requirements.get("record:branch")).toEqual(
        root.required_by.entries[0].requirements,
      );
      expect(result.nodes.some(({ id }) => id === "record:near")).toBe(true);
    },
  );

  it("retains a compact neighborhood that has no material gain from moving", async () => {
    const graph = canvasProgression(graphContents(sharedPrerequisites()));
    const sizes = new Map(
      [...graph.items].map(([id, item]) => [id, fixtureSize(item.kind)]),
    );
    const before = await layoutProgression(graph, sizes);
    const after = await layoutProgression(
      graph,
      sizes,
      before,
      "record:root",
      "compact",
    );
    expect(coordinates(after)).toEqual(coordinates(before));
  });
});
