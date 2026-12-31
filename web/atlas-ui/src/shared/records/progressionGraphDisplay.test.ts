import { describe, expect, it } from "vitest";
import {
  displayGraph,
  displayedCard,
  separateStacks,
  type DisplayGraph,
} from "./progressionGraphDisplay";
import type { GraphContents, GraphRelation } from "./progressionGraphModel";
import { arrangeDrawing } from "./progressionGraphArrangement";
import { focusGraphCard, frameGraphExpansion } from "./progressionGraphCamera";
import { connectorConflict } from "./progressionGraphConnectors";
import type { CardSize, GraphLayout } from "./progressionGraphLayout";
import { sizeForGraphLayout, orientGraphLayout } from "./progressionGraphOrientation";

function offer(
  source: string,
  target: string,
  id = source + "-" + target,
): GraphRelation {
  return {
    source,
    target,
    id,
    alternative: false,
    accessOnly: true,
    access: [
      {
        kind: "offer",
        id,
        label: "Class feat",
        provider: source,
        target,
        mechanism: { kind: "class_feat" },
        printed_level: 1,
        route_level: { kind: "printed" },
      },
    ],
  };
}

function siblings(...ids: string[]) {
  const contents: GraphContents = { items: new Map(), relations: new Map() };
  for (const id of ["slot", ...ids])
    contents.items.set(id, { kind: "record", label: "Same title", optionCount: 3 });
  for (const id of ids) {
    const edge = offer("slot", id);
    contents.relations.set(edge.id, edge);
  }
  return contents;
}

function measuredSiblings() {
  const graph = { anchor: "slot" };
  const ids = ["a", "b", "c"];
  const contents = siblings(...ids);
  const drawing = displayGraph(graph, contents, contents);
  const stack = [...drawing.relations.values()][0].target;
  const sizes = new Map<string, CardSize>(
    [...contents.items.keys()].map((id) => [id, { width: 160, height: 50 }]),
  );
  function shape(columns: number): CardSize {
    return {
      width: columns === 1 ? 200 : 398,
      height: columns === 1 ? 166 : 124,
      columns,
      memberBoxes: new Map(
        ids.map((id, i) => [
          id,
          {
            x: 8 + (i % columns) * 190,
            y: 37 + Math.floor(i / columns) * 42,
            width: 184,
            height: 38,
          },
        ]),
      ),
    };
  }
  sizes.set(stack, { ...shape(1), shapes: [shape(2)] });
  return { graph, contents, drawing, sizes };
}

describe("Drawn terminal siblings", () => {
  it("pins the requested member when a short stack can stay separate", async () => {
    const { drawing, sizes } = measuredSiblings();
    const options = { anchor: "c", viewport: { width: 1000, height: 500 } };
    const previous = (await arrangeDrawing(drawing, sizes, options))!;
    const pinned = displayedCard(previous, "c")!;
    expect(pinned.size.width).toBe(160);
    sizes.set("a", { width: 230, height: 50 });
    sizes.set("c", { width: 170, height: 50 });
    const next = await arrangeDrawing(drawing, sizes, {
      ...options,
      previous,
      change: "reflow",
    });
    const selected = displayedCard(next!, "c")!;
    expect(selected.size.width).toBe(170);
    expect(selected.position.x + 85).toBe(pinned.position.x + 80);
    expect(selected.position.y).toBe(pinned.position.y);
  });
  it.each(["top-down", "left-to-right"] as const)(
    "frames a new prerequisite without counting the two siblings left after a stack dissolves, %s",
    async (orientation) => {
      const viewport =
        orientation === "top-down"
          ? { width: 324, height: 380 }
          : { width: 380, height: 180 };
      const logicalViewport =
        orientation === "top-down"
          ? viewport
          : { width: viewport.height, height: viewport.width };
      const { graph, contents, drawing, sizes } = measuredSiblings();
      sizes.set("skill", { width: 160, height: 50 });
      const measured = sizeForGraphLayout(sizes, orientation);
      const options = { orientation, viewport: logicalViewport };
      const previous = await arrangeDrawing(drawing, measured, {
        ...options,
        anchor: "slot",
      });
      const before = orientGraphLayout(previous!, orientation);
      expect(before.nodes).toHaveLength(2);
      const camera = focusGraphCard(displayedCard(before, "c")!, viewport);
      contents.items.set("skill", { kind: "condition", label: "Skill" });
      contents.relations.set("skill", {
        id: "skill",
        source: "skill",
        target: "c",
        direct: true,
        alternative: false,
      });
      const layout = await arrangeDrawing(
        displayGraph(graph, contents, contents),
        measured,
        { ...options, anchor: "c", change: "up", previous },
      );
      const after = orientGraphLayout(layout!, orientation);
      expect(after.nodes).toHaveLength(5);
      const result = frameGraphExpansion(
        { before, anchor: "c" },
        after,
        viewport,
        camera,
      )!;
      expect(result.offscreen).toBe(false);
      expect(result.view.zoom).toBe(1);
      for (const id of ["skill", "c"]) {
        const { position, size } = displayedCard(after, id)!;
        const x = result.view.x + position.x;
        const y = result.view.y + position.y;
        expect(x).toBeGreaterThanOrEqual(0);
        expect(y).toBeGreaterThanOrEqual(0);
        expect(x + size.width).toBeLessThanOrEqual(viewport.width);
        expect(y + size.height).toBeLessThanOrEqual(viewport.height);
      }
    },
  );
  it.each(["left-to-right", "top-down"] as const)(
    "extracts and restores individual targets without placement state %s",
    async (orientation) => {
      const data = siblings("d", "a", "c", "b");
      const graph = { anchor: "slot" };
      const initial = displayGraph(graph, data, data);
      const group = [...initial.relations.values()][0].target;
      data.items.set("next", { kind: "record", label: "Next" });
      data.relations.set("branch", offer("a", "next", "branch"));
      const out = displayGraph(graph, data, data);
      expect(out.items.has("a")).toBe(true);
      expect(out.relations.get("branch")?.source).toBe("a");
      data.relations.delete("branch");
      data.items.delete("next");
      const returned = displayGraph(graph, data, data);
      expect(returned).toEqual(initial);
      expect(separateStacks(returned)?.relations).toEqual(data.relations);
      const boxes = new Map(
        ["a", "b", "c", "d"].map((id, i) => [
          id,
          { x: 10, y: 30 + i * 50, width: 200, height: 44 },
        ]),
      );
      const sizes = sizeForGraphLayout(
        new Map([
          ["slot", { width: 160, height: 50 }],
          [group, { width: 220, height: 240, memberBoxes: boxes }],
        ]),
        orientation,
      );
      const logical = await arrangeDrawing(returned, sizes, {
        anchor: "slot",
        orientation,
      });
      const layout = orientGraphLayout(logical!, orientation);
      const block = layout.nodes.find((n) => n.id === group)!;
      expect(displayedCard(layout, "d")).toMatchObject({
        id: "d",
        position: { x: block.position.x + 10, y: block.position.y + 180 },
        size: { width: 200, height: 44 },
      });
      expect(connectorConflict(layout)).toBeUndefined();
    },
  );
  it("keeps individual identities, hoists a shared member until its final use disappears, and regroups at a cut", () => {
    const contents = siblings("a", "b", "c", "d");
    const draw = () => displayGraph({ anchor: "a" }, contents, contents, "slot");
    const first = draw();
    const stem = [...first.relations.values()][0];
    expect(stem.group?.members.map((m) => m.relation)).toEqual([
      ...contents.relations.values(),
    ]);
    expect(first.items.size).toBe(2);
    const real = contents.relations.get("slot-a");
    contents.items.set("use", { kind: "any_of", label: "Any" });
    contents.relations.set("branch", {
      id: "branch",
      source: "a",
      target: "use",
      alternative: true,
    });
    contents.items.set("second", { kind: "record", label: "Other provider" });
    contents.relations.set("other", offer("second", "a", "other"));
    const extracted = draw();
    expect(
      extracted.relations.get(stem.id)?.group?.members.map((m) => m.relation.target),
    ).toEqual(["b", "c", "d"]);
    expect(extracted.relations.get("slot-a")).toBe(real);
    expect(extracted.relations.get("branch")).toBe(contents.relations.get("branch"));
    contents.relations.delete("branch");
    contents.items.delete("use");
    expect(draw().relations.get("slot-a")).toBe(real);
    // A second support hidden by canvas simplification also prevents grouping.
    expect(
      displayGraph(
        { anchor: "slot" },
        contents,
        siblings("a", "b", "c", "d"),
      ).items.has("a"),
    ).toBe(true);
    contents.relations.delete("other");
    contents.items.delete("second");
    expect(draw()).toEqual(first);
    expect(contents.items.size).toBe(5);
    expect(contents.relations.size).toBe(4);
  });
  it("keeps comparison roots, mixed or qualified routes, references and nonterminal expressions separate", () => {
    const contents = siblings("a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k");
    const change = (id: string, fields: Partial<GraphRelation>) =>
      Object.assign(contents.relations.get("slot-" + id)!, fields);
    change("d", { reference: true });
    change("e", { qualified: true });
    change("f", { leg: "result" });
    change("g", { alternative: true });
    change("h", {
      access: [...offer("slot", "h").access!, ...offer("slot", "h", "another").access!],
    });
    contents.items.set("i", { kind: "all_of", label: "All" });
    contents.items.set("j", {
      kind: "record",
      label: "Different",
      qualifications: ["Special"],
    });
    const graph = { anchor: "slot", comparisonRoots: new Set(["k"]) };
    const projection = displayGraph(graph, contents, contents);
    expect([...projection.items.keys()].filter((id) => contents.items.has(id))).toEqual(
      ["slot", "d", "e", "f", "g", "h", "i", "j", "k"],
    );
    change("a", { direct: true, witnesses: [] });
    expect(displayGraph(graph, contents, contents)).toEqual(contents);
  });
  it("retains each plain dependent's witness and level while excluding conditional inputs", () => {
    const contents = siblings("a", "b", "c", "d");
    for (const [id, edge] of contents.relations) {
      contents.items.get(edge.target)!.level = id.charCodeAt(5) - 95;
      contents.relations.set(id, {
        id,
        source: "slot",
        target: edge.target,
        alternative: false,
        direct: true,
        witnesses: [
          {
            id,
            clause: {
              path: id,
              label: "Slot",
              body: { kind: "record", record_key: "slot", qualification: "plain" },
              link_suffix: edge.target === "d" ? "in heavy armor" : undefined,
            },
          },
        ],
      });
    }
    const projection = displayGraph({ anchor: "slot" }, contents, contents);
    const group = [...projection.relations.values()].find((r) => r.group)?.group;
    expect(group?.label).toBe("Required by");
    expect(
      group?.members.map((m) => [m.item.level, m.relation.witnesses?.[0].id]),
    ).toEqual([
      [2, "slot-a"],
      [3, "slot-b"],
      [4, "slot-c"],
    ]);
    expect(projection.relations.get("slot-d")).toBe(contents.relations.get("slot-d"));
  });
});

// Measured card boxes with synthetic connections, independent of grouping.
// Adding 5-8 top-down or 15-6 left-to-right used to break existing lines.
it.each(
  (["left-to-right", "top-down"] as const).flatMap((orientation) =>
    [true, false].map((grouped) => ({ orientation, grouped })),
  ),
)(
  "routes every successive provider addition $orientation grouped=$grouped",
  async ({ orientation, grouped }) => {
    const providers = [
      [2, "Medic Dedication", 162],
      [3, "War Mage Dedication", 187],
      [1, "Battle Medicine", 150],
      [5, "Mage’s Field Dressing", 192],
      [14, "Arcana of Iron", 140],
      [15, "Holistic Care", 131],
    ] as const;
    const targets = [
      [6, "Doctor's Visitation", 170],
      [7, "Treat Condition", 149],
      [8, "Preventative Treatment", 196],
    ] as const;
    const graph: GraphContents = { items: new Map(), relations: new Map() };
    const sizes = new Map<string, { width: number; height: number }>();
    let previous: GraphLayout | undefined;
    for (const [a, source, width] of providers) {
      graph.items.set(source, { kind: "record", label: source });
      sizes.set(source, { width, height: 50 });
      for (const [b, target, w] of targets) {
        graph.items.set(target, { kind: "record", label: target });
        sizes.set(target, { width: w, height: b === 8 ? 61 : 50 });
        const edge = offer(source, target, a + "-" + b);
        graph.relations.set(edge.id, edge);
        if (a === 2 && b !== 8) continue;
        const drawing: DisplayGraph = grouped
          ? displayGraph({ anchor: providers[0][1] }, graph, graph)
          : graph;
        const measured = new Map(sizes);
        let anchor: string = a === 2 ? targets[0][1] : target;
        const represented: string[] = [];
        for (const relation of drawing.relations.values()) {
          if (relation.group) {
            measured.set(relation.target, { width: 196, height: 84 });
            for (const member of relation.group.members) {
              represented.push(member.relation.id);
              if (anchor === member.relation.target) anchor = relation.target;
            }
          } else represented.push(relation.id);
        }
        expect(represented.sort()).toEqual([...graph.relations.keys()].sort());
        const next: GraphLayout | undefined = await arrangeDrawing(
          drawing,
          sizeForGraphLayout(measured, orientation),
          {
            orientation,
            previous,
            change: "up",
            anchor,
          },
        );
        expect(next, edge.id).toBeDefined();
        expect(next!.edges.map((e) => e.id).sort()).toEqual(
          [...drawing.relations.keys()].sort(),
        );
        expect(
          connectorConflict(orientGraphLayout(next!, orientation)),
        ).toBeUndefined();
        previous = next;
      }
    }
  },
);
