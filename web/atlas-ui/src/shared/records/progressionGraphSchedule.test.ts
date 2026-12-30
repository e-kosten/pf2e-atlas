import { describe, expect, it } from "vitest";
import { arrangeDrawing } from "./progressionGraphArrangement";
import {
  displayGraph,
  displayedCard,
  displayedConnector,
  locateRowPorts,
  separateStacks,
  type DisplayGraph,
} from "./progressionGraphDisplay";
import {
  addGraphChoices,
  branchChoices,
  canvasProgression,
  graphContents,
  startGraphForItem,
  type GraphContents,
} from "./progressionGraphModel";
import { connectorConflict } from "./progressionGraphConnectors";
import { orientGraphLayout, sizeForGraphLayout } from "./progressionGraphOrientation";
import type { CardSize } from "./progressionGraphLayout";

const levels = [1, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20];
const slotId = (n: number, key = "owner") => "choice:" + key + "-" + n;
function schedule(picks: number[], key = "owner", timing = levels) {
  const subject = { kind: "record", record_key: key } as const;
  const root = { kind: "record", label: "Class", target: subject } as const;
  const choices = [
    ...branchChoices(root, {
      kind: "graph",
      direction: "outgoing",
      subject,
      offset: 0,
      page: {
        links: [],
        dependents: [],
        record_routes: [],
        decisions: {
          scheduled: {
            "Class feat slots": timing.map((level, index) => ({
              role: "decision",
              title: "Title " + index,
              witness: "witness-" + index,
              offer_maximum: level,
              subject: { kind: "choice", key: key + "-" + levels[index] },
            })),
          },
        },
      },
    }),
  ];
  const chosen = picks.map((n) => choices[levels.indexOf(n)]);
  const graph = addGraphChoices(startGraphForItem(root), root, chosen)!;
  return graphContents(graph);
}
function project(contents: GraphContents) {
  return displayGraph(
    { anchor: "record:owner" },
    contents,
    canvasProgression(contents),
  );
}
function rails(drawing: DisplayGraph) {
  return [...drawing.relations.values()].filter((e) => e.group?.schedule);
}
describe("Scheduled pick rails", () => {
  it.each([[2, 8, 10], levels].map((picks) => ({ picks })))(
    "retains source order and exact witnesses for $picks",
    ({ picks }) => {
      const contents = schedule([...picks].reverse());
      const drawing = project(contents);
      expect(drawing.items.size).toBe(2);
      const rail = rails(drawing)[0];
      expect(rail.group?.members.map((m) => m.item.offerMaximum)).toEqual(picks);
      expect(rail.group?.members.map((m) => m.relation.access?.[0].id)).toEqual(
        picks.map((n) => "witness-" + levels.indexOf(n)),
      );
      const separate = separateStacks(drawing)!;
      expect(separate.items).toEqual(contents.items);
      expect(separate.relations).toEqual(contents.relations);
    },
  );
  it("does not collapse duplicate levels, qualified picks, shared decisions or generic choices", () => {
    const picks = [1, 2, 4];
    expect(rails(project(schedule(picks, "owner", [2, 2, 4])))).toEqual([]);
    const contents = schedule(picks);
    const item = contents.items.get(slotId(1))!;
    item.qualifications = ["Special"];
    expect(rails(project(contents))).toEqual([]);
    delete item.qualifications;
    const relation = [...contents.relations.values()].find(
      (e) => e.target === slotId(1),
    )!;
    contents.relations.set("second", {
      ...relation,
      id: "second",
      source: "alternate",
    });
    contents.items.set("alternate", { kind: "record", label: "Alternate" });
    expect(rails(project(contents))).toEqual([]);
    contents.relations.delete("second");
    delete relation.access![0].scheduleGroup;
    expect(rails(project(contents))).toEqual([]);
  });
  it("keeps same-named picks from different providers independent", () => {
    const left = schedule([2, 8, 10]);
    const right = schedule([2, 8, 10], "other");
    const drawing = project({
      items: new Map([...left.items, ...right.items]),
      relations: new Map([...left.relations, ...right.relations]),
    });
    expect(
      rails(drawing)
        .map((e) => e.source)
        .sort(),
    ).toEqual(["record:other", "record:owner"]);
    for (const edge of rails(drawing))
      expect(edge.group?.members.every((m) => m.relation.source === edge.source)).toBe(
        true,
      );
  });
  it.each(["left-to-right", "top-down"] as const)(
    "maps two paths to independent measured endpoints and per-slot focus, %s",
    async (orientation) => {
      const contents = schedule([10, 8, 2]);
      for (const n of [2, 8]) {
        const target = "feat-" + n;
        contents.items.set(target, { kind: "record", label: target });
        contents.relations.set(target, {
          id: target,
          source: slotId(n),
          target,
          alternative: false,
          direct: true,
        });
      }
      const drawing = project(contents);
      const rail = rails(drawing)[0];
      const across = orientation === "left-to-right";
      const sizes = new Map<string, CardSize>(
        [...drawing.items.keys()].map((key) => [key, { width: 150, height: 50 }]),
      );
      const centers = [41, 100, 159];
      sizes.set(rail.target, {
        width: across ? 160 : 200,
        height: across ? 190 : 80,
        rows: new Map([2, 8, 10].map((n, i) => [slotId(n), centers[i]])),
        memberBoxes: new Map(
          [2, 8, 10].map((n, i) => [
            slotId(n),
            {
              x: across ? 10 : centers[i] - 20,
              y: across ? centers[i] - 18 : 31,
              width: across ? 140 : 40,
              height: 36,
            },
          ]),
        ),
      });
      const logical = sizeForGraphLayout(sizes, orientation);
      const routed = await arrangeDrawing(
        locateRowPorts(drawing, logical, across),
        logical,
        { anchor: "record:owner", orientation },
      );
      expect(routed).toBeDefined();
      const layout = orientGraphLayout(routed!, orientation);
      expect(connectorConflict(layout)).toBeUndefined();
      const block = displayedCard(layout, rail.target)!;
      for (const [index, n] of [2, 8].entries()) {
        const edge = layout.edges.find((e) => e.id === "feat-" + n)!;
        expect(edge.fromRow).toBe(slotId(n));
        const axis = across ? "y" : "x";
        expect(edge.data?.route?.[0][axis]).toBe(block.position[axis] + centers[index]);
        const member = displayedCard(layout, slotId(n))!;
        expect(member.id).toBe(slotId(n));
        expect(
          member.position[axis] + (across ? member.size.height : member.size.width) / 2,
        ).toBe(block.position[axis] + centers[index]);
        expect(
          displayedConnector(layout, rail.group!.members[index].relation.id)?.id,
        ).toBe(rail.id);
      }
    },
  );
});
