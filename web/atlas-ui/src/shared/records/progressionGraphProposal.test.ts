import { expect, it } from "vitest";
import {
  addGraphChoices,
  branchChoices,
  canvasProgression,
  cutGraph,
  collapseGraphBranch,
  witnessId,
  graphContents,
  relationUses,
  startGraphForItem,
  type GraphChoice,
  type GraphItem,
  type GraphModel,
} from "./progressionGraphModel";
import {
  proposedBatch,
  proposalInputs,
  expansionDirection,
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
  const choices = [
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
  ];
  const slot = choices.find(
    (choice) => choice.kind === "access" && choice.target === "choice:slot",
  );
  if (!slot) throw new Error("Missing scheduled class feat slot");
  const graph = addGraphChoices(startGraphForItem(fighter), fighter, choices)!;
  const first = offer(graph.anchor, feat, "one"),
    second = offer("choice:slot", feat, "two");
  return { graph, first, second, slot };
}

it("merges overlapping occurrences for one owner and rejects already drawn rows", () => {
  const { graph, first } = setup();
  const before = frame(graph);
  const other = offer(graph.anchor, feat, "two");
  const additions: GraphAddition[] = [first, other].map((choice) => ({
    direction: "down",
    row: { choice },
  }));
  const after = proposedBatch(before, fighter, additions)!;
  expect(after.nodes.size).toBe(graph.nodes.size + 1);
  expect(after.access.size).toBe(graph.access.size + 1);
  expect([...graphContents(after).relations.values()].flatMap(relationUses)).toEqual(
    expect.arrayContaining([first.id, other.id]),
  );
  expect(proposedBatch(frame(after), fighter, additions)).toBeUndefined();
  expect(before.canvas.items.has("record:feat")).toBe(false);
});

const skill = {
  body: { kind: "record", record_key: "skill", qualification: "plain" },
  label: "Training",
  path: "/skill",
  navigation: {
    record_key: "skill",
    embedded_path: [],
    field: null,
    passage: null,
    source_fingerprint: null,
  },
} as const;

function requires(item: GraphItem, id: string): GraphChoice {
  return {
    id: witnessId(id, skill.path),
    item,
    kind: "prerequisite",
    clause: { ...skill, navigation: { ...skill.navigation, embedded_path: [] } },
    label: "Training",
    requirementLabel: "Training",
  };
}

it("drops disconnected cards when a hidden shared input is the only other path", () => {
  const start = startGraphForItem(fighter);
  const first = offer(start.anchor, feat, "one");
  const graph = addGraphChoices(start, fighter, [
    requires(fighter, start.anchor),
    first,
    requires(feat, "record:feat"),
  ])!;
  const hidden = cutGraph(graph, { uses: [witnessId("record:feat", skill.path)] })!;
  const { contents, canvas } = frame(hidden);
  expect(canvas.items.size).toBe(3);
  const after = collapseGraphBranch(hidden, start.anchor, "down", contents, canvas)!;
  expect([...graphContents(after).items.keys()]).toEqual([
    start.anchor,
    "record:skill",
  ]);
  expect(after.hidden?.size).toBe(0);
  expect(graphContents(after)).toEqual(
    graphContents(cutGraph(hidden, { uses: [first.id] })!),
  );
});

it("previews the union of mixed directions independently of selection order", () => {
  const { graph, first } = setup();
  const before = frame(graph);
  const inputs = proposalInputs(before, graph.anchor, fighter);
  const rows: GraphAddition[] = [
    { direction: "up", row: { choice: requires(fighter, graph.anchor) } },
    { direction: "down", row: { choice: first } },
  ];
  for (const additions of [rows, [...rows].reverse()]) {
    expect(
      expansionDirection({ kind: "add-rows", owner, id: graph.anchor, additions }),
    ).toBe("down");
    expect(inputs(additions)).toBe("");
    const added = proposedBatch(before, fighter, additions)!;
    expect([...graphContents(added).items.keys()]).toEqual(
      expect.arrayContaining(["record:skill", "record:feat"]),
    );
  }
  const dependent: GraphAddition = {
    direction: "down",
    row: {
      choice: {
        ...requires(feat, "record:feat"),
        kind: "dependent",
        clause: { ...skill, navigation: { ...skill.navigation, embedded_path: [] } },
        requirementLabel: skill.label,
      },
    },
  };
  expect(inputs([dependent])).toBe("Also adds Training");
  expect(inputs([dependent, rows[0]])).toBe("");
  expect(inputs([dependent])).toBe("Also adds Training");
});

it("removes a slot and every incident use while a minus cuts just the selected offer", () => {
  const { graph, first, second, slot } = setup();
  const withFeat = addGraphChoices(graph, fighter, [first])!;
  const full = addGraphChoices(withFeat, graph.nodes.get("choice:slot")!, [second])!;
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
  expect([...next.relations.values()].flatMap(relationUses)).toContain(first.id);
  const effects = removalEffects(before, removed, "choice:slot", true);
  expect(effects.edges.size).toBe(2);
  expect(effects.retained).toContain("Feat");
  expect(
    graphContents(addGraphChoices(removed, fighter, [slot])!).items.has("choice:slot"),
  ).toBe(true);
});
