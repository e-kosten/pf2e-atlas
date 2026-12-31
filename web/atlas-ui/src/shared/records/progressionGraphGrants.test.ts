import { expect, it } from "vitest";
import type { ProgressionAccessOccurrenceView } from "../../generated/atlas";
import { rootNavigation } from "./useReferenceReading";
import { arrangeDrawing } from "./progressionGraphArrangement";
import { connectorConflict } from "./progressionGraphConnectors";
import {
  displayGraph,
  displayedCard,
  displayedConnector,
  displayedGroupEdge,
  separateStacks,
} from "./progressionGraphDisplay";
import { inputExtent, type CardSize } from "./progressionGraphLayout";
import {
  graphContents,
  connectorKey,
  type GraphModel,
  type GraphItem,
} from "./progressionGraphModel";
import {
  orientGraphLayout,
  sizeForGraphLayout,
  type GraphOrientation,
} from "./progressionGraphOrientation";
import { groupRemoval, matchesGroup, planRemoval } from "./progressionGraphProposal";
import type { GraphFrame } from "./progressionGraphTransition";

const lore = "record:lore";
function record(key: string): GraphItem {
  return {
    kind: "record",
    label: key.replace(/\d+$/, ""),
    navigation: rootNavigation(key),
  };
}
function grant(
  provider: string,
  level: number | null = 1,
  duplicate?: boolean,
): ProgressionAccessOccurrenceView {
  return {
    provider,
    target: "lore",
    kind: "declared_grant",
    label: "Grant",
    id: provider,
    mechanism: { kind: "declared_grant" },
    route_level: level == null ? undefined : { kind: "granted", level },
    qualification: {
      prerequisite_policy: "applies",
      route_requirements: { kind: "covered" },
    },
    evidence: [
      {
        kind: "grant",
        location: { record: provider, embedded_path: [], field: "/grant" },
      },
    ],
    award: {
      receipt: {
        role: "automatic",
        lane: "declared",
        field: "/grant",
        target: "lore",
        declaration: { evaluation: "on_grant", allow_duplicate: duplicate },
      },
      timing: { trigger: "acquisition", earliest_level: level },
    },
  };
}
function model(grants: ProgressionAccessOccurrenceView[]) {
  const graph: GraphModel = {
    anchor: lore,
    nodes: new Map([[lore, record("lore")]]),
    requirements: new Map(),
    access: new Map(),
  };
  for (const route of grants) {
    const source = "record:" + route.provider;
    graph.nodes.set(source, record(route.provider));
    const id = connectorKey(source, lore);
    graph.access.set(id, {
      source,
      target: lore,
      routes: [...(graph.access.get(id)?.routes ?? []), route],
    });
  }
  return graph;
}
const equivalent = (n: number) =>
  Array.from({ length: n }, (_, i) => grant("Source" + i, 1, true));
function project(graph: GraphModel) {
  const contents = graphContents(graph);
  return displayGraph(graph, contents, contents);
}
it("uses all drawn uses, preserves homonyms and extracts a bridge only for its extra use", () => {
  const grants = equivalent(8);
  grants[0].evidence!.push(...grants[0].evidence!);
  const graph = model(grants);
  const contents = graphContents(graph);
  const before = project(graph);
  expect(before.items.size).toBe(2);
  const stem = [...before.relations.values()][0];
  expect(stem.target).toBe(lore);
  expect(stem.group?.members.map((m) => m.id)).toEqual(
    grants.map((g) => "record:" + g.provider),
  );
  const restored = separateStacks(before)!;
  expect(restored.relations).toEqual(contents.relations);
  expect(restored.items).toEqual(contents.items);
  const bridge = "record:Source0";
  const other = "record:diehard";
  graph.nodes.set(other, record("diehard"));
  graph.access.set("bridge", {
    source: bridge,
    target: other,
    routes: [{ ...grants[0], target: "diehard" }],
  });
  expect(project(graph).items.has(bridge)).toBe(true);
  graph.access.delete("bridge");
  expect(project(graph)).toEqual(before);
  const hidden = graphContents(graph);
  hidden.relations.set("hidden", {
    source: other,
    target: bridge,
    id: "hidden",
    alternative: false,
    direct: true,
  });
  expect(displayGraph(graph, hidden, contents).items.has(bridge)).toBe(true);
  graph.comparisonRoots = new Set([bridge]);
  graph.support = "record:Source1";
  const protectedDrawing = displayGraph(graph, contents, contents, "record:Source2");
  expect([...protectedDrawing.items.keys()]).toEqual(
    expect.arrayContaining([bridge, graph.support, "record:Source2"]),
  );
});
it("requires an affirmative matching receipt and ordinary covered qualification", () => {
  const grants = equivalent(15);
  grants[0].award!.condition = {
    kind: "test",
    value: { kind: "different_pick", producer: 0 },
  };
  grants[1].award!.receipt.role = "conditional";
  grants[2].award!.receipt.role = "offer";
  grants[3].award!.receipt.target = "other";
  grants[4].qualification!.prerequisite_policy = "waived";
  grants[5].qualification!.route_requirements = { kind: "waived" };
  grants[6].notes = ["special"];
  grants[7].award!.timing.trigger = "unknown";
  grants[8].mechanism = { kind: "scheduled_grant" };
  grants[9].award = undefined;
  grants[10].qualification = undefined;
  grants[11].award!.receipt.declaration!.in_memory_only = false;
  const g = project(model(grants));
  expect(g.items.size).toBe(14);
  expect(
    [...g.relations.values()].find((e) => e.group)?.group?.members.map((m) => m.id),
  ).toEqual(["record:Source12", "record:Source13", "record:Source14"]);
});
function census() {
  const automatic = equivalent(44);
  const conditional = grant("Source43");
  conditional.id = "another";
  conditional.award!.receipt.role = "conditional";
  const scholar = grant("Scholar", null, true);
  scholar.award!.receipt.role = "conditional";
  return model([
    ...automatic,
    conditional,
    scholar,
    ...[4, 5, 12, 20].map((n) => grant("Other" + n, n, true)),
    ...Array.from({ length: 9 }, (_, i) =>
      grant("Background" + i, null, i < 7 ? undefined : true),
    ),
  ]);
}
async function paint(
  graph: GraphModel,
  orientation: GraphOrientation,
  previous?: GraphFrame,
  anchor = lore,
): Promise<GraphFrame> {
  const contents = graphContents(graph);
  const drawing = displayGraph(graph, contents, contents);
  const sizes = new Map<string, CardSize>(
    [...contents.items.keys()].map((id) => [id, { width: 160, height: 50 }]),
  );
  for (const [id, item] of drawing.items) {
    if (item.kind !== "group") continue;
    sizes.set(id, {
      width: 420,
      height: 50 + 50 * Math.ceil(item.members.length / 2),
      columns: 2,
      memberBoxes: new Map(
        item.members.map(({ id }, i) => [
          id,
          {
            x: 10 + (i % 2) * 200,
            y: 40 + Math.floor(i / 2) * 50,
            width: 190,
            height: 44,
          },
        ]),
      ),
    });
  }
  const logicalLayout = (await arrangeDrawing(
    drawing,
    sizeForGraphLayout(sizes, orientation),
    { anchor, orientation, previous: previous?.logicalLayout, change: "down" },
  ))!;
  const layout = orientGraphLayout(logicalLayout, orientation);
  expect(connectorConflict(layout)).toBeUndefined();
  return {
    graph,
    orientation,
    contents,
    canvas: contents,
    logicalLayout,
    layout,
    version: Symbol(),
  };
}

it.each(["top-down", "left-to-right"] as const)(
  "counts strokes, validates the shown stack and cuts exactly its uses, %s",
  async (orientation) => {
    const graph = census();
    const frame = await paint(graph, orientation);
    expect(frame.canvas.items.size).toBe(59);
    const stems = frame.layout.edges.filter((e) => e.group);
    expect(stems.map((e) => e.group?.members.length).sort((a, b) => a! - b!)).toEqual([
      7, 43,
    ]);
    expect(frame.layout.edges).toHaveLength(10);
    expect(displayedCard(frame.logicalLayout, lore)?.size.width).toBe(
      Math.max(orientation === "top-down" ? 160 : 50, inputExtent(10)),
    );
    for (const stem of stems) {
      const group = stem.group!;
      expect(displayedGroupEdge(frame.layout, stem.source)).toBe(stem);
      expect(displayedGroupEdge(frame.layout, lore)).toBeUndefined();
      for (const m of group.members) {
        expect(displayedCard(frame.layout, m.id)?.data).toBe(m.item);
        expect(displayedConnector(frame.layout, m.relation.id)).toBe(stem);
      }
      const cut = groupRemoval(frame, stem.source)!;
      expect(cut.id).toBe(lore);
      expect(cut.uses).toHaveLength(group.members.length);
      const plan = planRemoval(frame, cut)!;
      expect(plan.effects.removed).toHaveLength(cut.members.length);
      const removed = new Set(group.members.map((member) => member.id));
      const retained = graphContents(plan.graph).items;
      expect(new Set(retained.keys())).toEqual(
        new Set([...frame.canvas.items.keys()].filter((id) => !removed.has(id))),
      );
      expect(retained.has("record:Source43")).toBe(true);
      const revised = {
        ...frame,
        layoutRevision: Symbol(),
        layout: structuredClone(frame.layout),
      };
      expect(matchesGroup(revised, { ...cut, uses: [...cut.uses].reverse() })).toBe(
        true,
      );
      expect(matchesGroup(revised, { ...cut, role: "answers" })).toBe(false);
      expect(matchesGroup(revised, { ...cut, members: cut.members.slice(1) })).toBe(
        false,
      );
      expect(matchesGroup(revised, { ...cut, uses: cut.uses.slice(1) })).toBe(false);
      expect(
        planRemoval({ ...frame, layout: { nodes: [], edges: [] } }, cut),
      ).toBeUndefined();
    }
  },
);

it.each(["scheduled", "fixed"] as const)(
  "separates %s grants from declarations and preserves a shared port",
  async (lane) => {
    const grants = equivalent(6);
    for (const route of grants.slice(3)) {
      route.kind = "grant";
      route.mechanism = {
        kind: lane === "scheduled" ? "scheduled_grant" : "fixed_grant",
      };
      route.award!.receipt.lane = lane;
    }
    const frame = await paint(model(grants), "top-down");
    expect(frame.layout.edges).toHaveLength(2);
    const offsets = frame.layout.edges.map((edge) => edge.data?.targetOffset);
    expect(offsets.every(Number.isFinite)).toBe(true);
    expect(new Set(offsets).size).toBe(2);
    const groups = frame.layout.edges.map((edge) => {
      expect(edge.target).toBe(lore);
      return edge.group!.members.map((member) => member.id).sort();
    });
    expect(groups).toEqual(
      expect.arrayContaining([
        ["record:Source0", "record:Source1", "record:Source2"],
        ["record:Source3", "record:Source4", "record:Source5"],
      ]),
    );
  },
);
it.each(["top-down", "left-to-right"] as const)(
  "keeps a provider centered across extraction and return, %s",
  async (orientation) => {
    const graph = model(equivalent(6));
    const before = await paint(graph, orientation);
    const id = "record:Source5";
    const next = "record:diehard";
    const middle = (frame: GraphFrame) => {
      const { position, size } = displayedCard(frame.layout, id)!;
      return [position.x + size.width / 2, position.y + size.height / 2];
    };
    const route = grant("Source5");
    route.target = "diehard";
    route.award!.receipt.target = "diehard";
    graph.nodes.set(next, record("diehard"));
    graph.access.set("bridge", { source: id, target: next, routes: [route] });
    const out = await paint(graph, orientation, before, id);
    expect(out.layout.nodes.some((n) => n.id === id)).toBe(true);
    expect(middle(out)).toEqual(middle(before));
    graph.access.delete("bridge");
    const returned = await paint(graph, orientation, out, id);
    expect(returned.layout.nodes.some((n) => n.id === id)).toBe(false);
    expect(middle(returned)).toEqual(middle(out));
  },
);
