import { expect, it } from "vitest";
import {
  addGraphChoices,
  branchChoices,
  canvasProgression,
  cutGraph,
  graphContents,
  relationUses,
  startGraphForItem,
  type GraphChoice,
  type GraphItem,
  type GraphModel,
} from "./progressionGraphModel";
import {
  proposedBatch,
  removableCard,
  removalEffects,
  type GraphAddition,
} from "./progressionGraphProposal";
import type { GraphFrame } from "./progressionGraphTransition";

const owner = { kind: "record", record_key: "fighter" } as const;
const fighter = { kind: "record", label: "Fighter", target: owner } as const;
const feat = {
  kind: "record",
  label: "Feat",
  target: { kind: "record", record_key: "feat" },
} as const;

function frame(graph: GraphModel): GraphFrame {
  const contents = graphContents(graph);
  const canvas = canvasProgression(contents);
  const layout = { nodes: [], edges: [] };
  return {
    version: Symbol(),
    orientation: "left-to-right",
    graph,
    contents,
    canvas,
    layout,
    logicalLayout: layout,
  };
}

function offer(from: string, item: GraphItem, key: string): GraphChoice {
  const target = "record:feat";
  return {
    kind: "access",
    label: "Feat",
    id: JSON.stringify([from, target, key]),
    source: from,
    target,
    item,
    route: {
      kind: "build_link",
      id: key,
      label: "Member",
      role: "membership",
      evidence: null,
      level: null,
    },
  };
}

function setup() {
  const [slot, fact] = [
    ...branchChoices(fighter, {
      kind: "graph",
      subject: owner,
      direction: "outgoing",
      offset: 0,
      page: {
        links: [],
        dependents: [],
        decisions: {
          scheduled: {
            "Class feat slots": [
              {
                role: "decision",
                witness: "slot",
                offer_maximum: 8,
                subject: { kind: "choice", key: "slot" },
                title: "Class feat",
              },
            ],
          },
          facts: [
            {
              role: "fact",
              witness: "fact",
              subject: { kind: "requirement", key: "fact" },
              title: "Fact",
            },
          ],
        },
      },
    }),
  ].reverse();
  const graph = addGraphChoices(startGraphForItem(fighter), fighter, [slot, fact])!;
  const first = offer(graph.anchor, feat, "one"),
    second = offer("choice:slot", feat, "two");
  const additions: GraphAddition[] = [
    { id: graph.anchor, owner, direction: "down", row: { choice: first } },
    {
      id: "choice:slot",
      owner: { kind: "choice", key: "slot" },
      direction: "down",
      row: { choice: second },
    },
  ];
  return { graph, additions, slot };
}

it("keeps shared destinations and all requested uses independent of selection order", () => {
  const { graph, additions } = setup();
  const before = frame(graph);
  const after = proposedBatch(before, additions)!;
  expect(after).toEqual(proposedBatch(before, [...additions].reverse()));
  expect(after.nodes.size).toBe(graph.nodes.size + 1);
  expect(after.access.size).toBe(graph.access.size + 2);
  expect(
    proposedBatch(before, [...additions, { ...additions[0], id: "stale" }]),
  ).toBeUndefined();
  expect(before.canvas.items.has("record:feat")).toBe(false);
});

it("removes a slot and every incident use while a minus cuts just the selected offer", () => {
  const { graph, additions, slot } = setup();
  const full = proposedBatch(frame(graph), additions)!;
  const before = frame(full);
  expect(removableCard(before, "choice:slot")).toBe(true);
  expect(cutGraph(full, { nodes: [graph.anchor] })).toBeUndefined();
  expect(cutGraph(full, { nodes: ["choice:slot", "missing"] })).toBeUndefined();
  const withoutFact = cutGraph(full, { nodes: ["requirement:fact"] })!;
  expect(graphContents(withoutFact).items.has("requirement:fact")).toBe(false);
  expect(graphContents(withoutFact).items.has("choice:slot")).toBe(true);
  const cut = cutGraph(full, { uses: [slot.id] })!;
  expect(graphContents(cut).items.has("choice:slot")).toBe(true);
  const removed = cutGraph(full, { nodes: ["choice:slot", "choice:slot"] })!;
  const next = graphContents(removed);
  expect(next.items.has("choice:slot")).toBe(false);
  expect(next.items.has("record:feat")).toBe(true);
  expect([...next.relations.values()].flatMap(relationUses)).toContain(
    additions[0].row.choice.id,
  );
  const effects = removalEffects(before, removed, "choice:slot", true);
  expect(effects.edges.size).toBe(2);
  expect(effects.retained).toContain("Feat");
  expect(
    graphContents(addGraphChoices(removed, fighter, [slot])!).items.has("choice:slot"),
  ).toBe(true);
});
