import { describe, expect, it } from "vitest";
import { arrangeDrawing } from "./progressionGraphArrangement";
import { connectorConflict } from "./progressionGraphConnectors";
import type { GraphContents, GraphRelation } from "./progressionGraphModel";
import type { CardSize, GraphLayout } from "./progressionGraphLayout";
import { orientGraphLayout, sizeForGraphLayout } from "./progressionGraphOrientation";

const receiver = "Alchemical Crafting";
const provider = "Alchemical Sciences Methodology";
const slot = "General feat · Level 3";

function access(source: string, target: string): GraphRelation {
  const id = source + " → " + target;
  return {
    source,
    target,
    id,
    alternative: false,
    accessOnly: true,
    access: [
      {
        kind: "build_link",
        role: "decision",
        id,
        label: target,
        level: null,
        evidence: null,
      },
    ],
  };
}

// Measured card sizes for Fighter → General feat · Level 3 with one
// requirement and ten declared grants drawn on Alchemical Crafting.
function crafting() {
  const graph: GraphContents = { items: new Map(), relations: new Map() };
  const sizes = new Map<string, CardSize>();
  function add(id: string, width: number, height = 50) {
    graph.items.set(id, {
      label: id,
      kind: id === slot || id === "Trained in Crafting" ? "condition" : "record",
    });
    sizes.set(id, { width, height });
  }
  function connect(edge: GraphRelation) {
    graph.relations.set(edge.id, edge);
  }
  add("Fighter", 163);
  add(slot, 186);
  add(receiver, 177);
  add("Trained in Crafting", 170);
  connect(access("Fighter", slot));
  connect(access(slot, receiver));
  connect({
    source: "Trained in Crafting",
    target: receiver,
    alternative: false,
    id: "skill",
    direct: true,
  });
  add("Alchemical Scholar", 174);
  add(provider, 196, 76);
  add("Alchemy", 104);
  add("Munitions Crafter", 192);
  add("Scholar's Inheritance", 188);
  add("Skilled Herbalist", 192);
  add("Alkenstar Tinker", 155);
  add("Inexplicably Expelled", 186);
  add("Pyre Tender", 126);
  add("Wonder Taster", 143);
  for (const id of [...graph.items.keys()].slice(4)) connect(access(id, receiver));
  return { graph, sizes, add, connect };
}

function expectVisibleInputs(logical: GraphLayout, target = receiver) {
  expect(connectorConflict(logical)).toBeUndefined();
  const edges = logical.edges.filter((e) => e.target === target);
  const {
    position: { x, y },
    size: { width, height },
  } = logical.nodes.find((n) => n.id === target)!;
  expect(edges).toHaveLength(12);
  const ends = edges.map((e) => e.data!.route![e.data!.route!.length - 1]);
  for (const [index, p] of ends.entries()) {
    expect(p.x).toBeGreaterThanOrEqual(x);
    expect(p.x).toBeLessThanOrEqual(x + width);
    expect(p.y).toBeGreaterThanOrEqual(y);
    expect(p.y).toBeLessThanOrEqual(y + height);
    expect(p.x === x || p.x === x + width || p.y === y || p.y === y + height).toBe(
      true,
    );
    for (const other of ends.slice(index + 1)) {
      expect(Math.hypot(other.x - p.x, other.y - p.y)).toBeGreaterThanOrEqual(12);
    }
  }
}

describe.each(["left-to-right", "top-down"] as const)(
  "Dense incoming connections %s",
  (orientation) => {
    const viewport =
      orientation === "top-down"
        ? { width: 974, height: 683 }
        : { width: 683, height: 974 };
    it("keeps a cross-linked fan attached when the ordered row cannot fit", async () => {
      const graph: GraphContents = { items: new Map(), relations: new Map() };
      const sizes = new Map<string, CardSize>();
      for (let i = 0; i <= 12; i++) {
        const id = String(i);
        sizes.set(id, { width: 150, height: 50 });
        graph.items.set(id, { kind: "record", label: id });
        if (i) {
          const edge = access(id, "0");
          graph.relations.set(edge.id, edge);
        }
      }
      for (const edge of [access("1", "2"), access("2", "3")])
        graph.relations.set(edge.id, edge);
      const logical = await arrangeDrawing(
        graph,
        sizeForGraphLayout(sizes, orientation),
        { viewport, orientation, anchor: "0", change: "up" },
      );
      expect(logical?.edges).toHaveLength(14);
      expectVisibleInputs(logical!, "0");
      expectVisibleInputs(orientGraphLayout(logical!, orientation), "0");
    });
    it("keeps all twelve incoming paths readable around a straight original path", async () => {
      const { graph, sizes } = crafting();
      const logical = (await arrangeDrawing(
        graph,
        sizeForGraphLayout(sizes, orientation),
        { viewport, orientation, anchor: receiver },
      ))!;
      expectVisibleInputs(logical);
      expect(
        new Set(
          logical.edges.filter((e) => e.target === receiver).map((e) => e.targetHandle),
        ),
      ).toEqual(new Set(["up", "left", "right"]));
      expect(logical.edges.find((e) => e.source === slot)?.data?.route).toHaveLength(2);
      const layout = orientGraphLayout(logical, orientation);
      expectVisibleInputs(layout);
      const width =
        Math.max(...layout.nodes.map((n) => n.position.x + n.size.width)) -
        Math.min(...layout.nodes.map((n) => n.position.x));
      const height =
        Math.max(...layout.nodes.map((n) => n.position.y + n.size.height)) -
        Math.min(...layout.nodes.map((n) => n.position.y));
      expect(width).toBeLessThanOrEqual(974);
      expect(height).toBeLessThanOrEqual(683);
      expect(layout.nodes.find((n) => n.id === receiver)!.size.height).toBeLessThan(
        100,
      );
    });
    it("keeps each endpoint clear when a provider gains another destination", async () => {
      const { graph, sizes, add, connect } = crafting();
      const previous = (await arrangeDrawing(
        graph,
        sizeForGraphLayout(sizes, orientation),
        { viewport, orientation, anchor: receiver },
      ))!;
      add("Quick Tincture", 153);
      connect(access(provider, "Quick Tincture"));
      const logical = (await arrangeDrawing(
        graph,
        sizeForGraphLayout(sizes, orientation),
        { viewport, orientation, previous, anchor: provider },
      ))!;
      expect(logical.nodes).toHaveLength(15);
      expect(logical.edges.filter((e) => e.source === provider)).toHaveLength(2);
      expectVisibleInputs(logical);
      expectVisibleInputs(orientGraphLayout(logical, orientation));
      // Multiple branches from one provider return to layered placement.
      // The packed side ports must be replaced by an ordered row.
      add("Formula Book (Blank)", 191);
      connect(access(provider, "Formula Book (Blank)"));
      const unfolded = (await arrangeDrawing(
        graph,
        sizeForGraphLayout(sizes, orientation),
        { viewport, orientation, previous: logical, anchor: provider },
      ))!;
      expect(unfolded.nodes).toHaveLength(16);
      const inputs = unfolded.edges.filter((e) => e.target === receiver);
      expect(inputs.every((e) => e.targetHandle === "up")).toBe(true);
      expectVisibleInputs(unfolded);
      expectVisibleInputs(orientGraphLayout(unfolded, orientation));
    });
  },
);
