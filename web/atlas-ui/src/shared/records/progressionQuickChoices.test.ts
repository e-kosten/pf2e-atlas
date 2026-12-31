import { expect, it } from "vitest";
import type { InspectedChoice } from "./progressionGraphInspection";
import type { GraphItem } from "./progressionGraphModel";
import type { QuickSource } from "./progressionGraphSession";
import {
  levelSections,
  quickConnection,
  projectQuickConnection,
} from "./progressionGraphInspection";
import {
  canPreviewChoice,
  filterQuickSections,
  quickSections,
} from "./progressionQuickChoices";
import { section } from "./progressionSections";

function owner(id: string) {
  return { kind: "record", record_key: id } as const;
}

function member(label: string, level = 1): InspectedChoice {
  return {
    choice: {
      id: label,
      kind: "access",
      source: "slot",
      target: label,
      memberLevel: level,
      label,
      item: { kind: "record", label, level, target: owner(label) },
      route: {
        kind: "build_link",
        id: label,
        label: "Member",
        role: "membership",
        evidence: null,
        level: null,
      },
    },
  };
}

function source(id: string, rows: InspectedChoice[], pending = false): QuickSource {
  const offers = { ...section("direct_options"), rows };
  return {
    owner: owner(id),
    complete: new Set(pending ? [] : [offers.key]),
    sections: new Map([["down", [offers]]]),
    pending,
    ambiguous: false,
    retry: [],
  };
}

it("keeps the book address independent from the graph destination and preserves extra evidence", () => {
  const items = new Map<string, GraphItem>([
    ["slot", { kind: "record", label: "General feat", target: owner("slot") }],
  ]);
  const row = member("Elf");
  const project = () =>
    quickSections("slot", source("slot", [row]), items)[0].entries[0];
  expect(project().navigation).toBeUndefined();
  const { choice } = row;
  if (choice.kind !== "access") throw new Error("Expected a member");
  expect(canPreviewChoice(project())).toBe(true);
  delete choice.item.target;
  expect(canPreviewChoice(project())).toBe(false);
  choice.route.notes = ["Only at this level"];
  expect(canPreviewChoice(project())).toBe(true);
  delete choice.route.notes;
  choice.item.target = owner("Elf");
  choice.read = {
    record_key: "elf",
    embedded_path: [],
    field: null,
    passage: null,
    source_fingerprint: null,
  };
  choice.item.linkTarget = { kind: "pool", key: "elf-feats", visit_scope: "scoped" };
  expect(project()).toMatchObject({
    navigation: choice.read,
    target: choice.item.linkTarget,
  });
  expect(quickConnection(row)).toBe(false);
  choice.route.notes = ["Only at this level"];
  expect(quickConnection(project().addition.row)).toBe(true);
  delete choice.route.notes;
  choice.memberLevel = 7;
  expect(quickConnection(project().addition.row)).toBe(true);
  choice.memberLevel = 1;
  row.occurrences = [choice, { ...choice, id: "other" }];
  expect(quickConnection(project().addition.row)).toBe(true);
});

it("preserves a partial level's identity and checked rows when more levels arrive", () => {
  const items = new Map<string, GraphItem>([
    ["slot", { kind: "record", label: "General feat", target: owner("slot") }],
  ]);
  const first = Array.from({ length: 72 }, (_, i) => member("Feat " + i));
  const head = source("slot", first, true);
  // The list and inspector can still omit a redundant single level.
  expect(levelSections(head.sections.get("down")![0])).toEqual([]);
  const [before] = quickSections("slot", head, items);
  expect(before.complete).toBe(false);
  expect(before.direct).toHaveLength(0);
  expect(before.children[0].heading).toBe("Level 1");
  const key = before.children[0].entries[0].key;

  const all = source("slot", [...first, member("Other", 2)]);
  const [after] = quickSections("slot", all, items);
  expect(after.complete).toBe(true);
  expect(after.children[0].key).toBe(before.children[0].key);
  expect(after.children.map((part) => part.entries.length)).toEqual([72, 1]);
  const [picked] = filterQuickSections([after], { checked: new Set([key]) });
  expect(picked.entries.map((entry) => entry.title)).toEqual(["Feat 0"]);
});

it("keeps identically named choices on different owners distinct and omits drawn rows", () => {
  const items = new Map<string, GraphItem>();
  const sources = new Map<string, QuickSource>();
  for (const id of ["first", "second"]) {
    items.set(id, { kind: "record", label: "Overlapping offer", target: owner(id) });
    sources.set(
      id,
      source(id, [
        member("Shared"),
        member("Shared"),
        { ...member("Shown"), connector: "line" },
      ]),
    );
  }
  const [first, second] = [...sources].map(([id, src]) => {
    const groups = quickSections(id, src, items);
    expect(groups[0].entries.map((entry) => entry.title)).toEqual(["Shared"]);
    return filterQuickSections(groups, { filter: "shared" })[0];
  });
  expect([first.drawn, second.drawn]).toEqual([1, 1]);
  expect(first.entries).toHaveLength(1);
  expect(second.entries).toHaveLength(1);
  const checked = new Set([first.entries[0].key]);
  expect(filterQuickSections([first], { checked })).toHaveLength(1);
  expect(filterQuickSections([second], { checked })).toEqual([]);
});

it("keeps downstream counts separate, searchable and absent for terminal options", () => {
  const items = new Map<string, GraphItem>([
    ["slot", { kind: "record", label: "General feat", target: owner("slot") }],
  ]);
  const rows = [1, 3, 0, undefined].map((count, i) => {
    const row = member("Feat " + i, 3);
    row.choice.item.optionCount = count;
    return row;
  });
  const groups = quickSections("slot", source("slot", rows), items);
  expect(groups[0].entries.map((row) => row.leadsTo)).toEqual([
    "Leads to 1 option",
    "Leads to 3 options",
    undefined,
    undefined,
  ]);
  for (const row of groups[0].entries) {
    expect(row.details).toContain("Level 3");
    expect(row.details).not.toContain("Leads to");
  }
  expect(
    filterQuickSections(groups, { filter: "leads to 1" })[0].entries.map(
      (row) => row.title,
    ),
  ).toEqual(["Feat 0"]);
});

it("filters remaining downstream choices before counting or selecting a nested group", () => {
  const items = new Map<string, GraphItem>([
    ["slot", { kind: "record", label: "Slot", target: owner("slot") }],
  ]);
  const rows = [
    member("Terrain Stalker"),
    member("Terrain Expertise"),
    member("Terrain Leads to 5 options"),
    member("Other", 2),
    member("Terrain already drawn", 2),
  ];
  rows[0].choice.item.optionCount = 1;
  rows[1].choice.item.optionCount = 0;
  rows[3].choice.item.optionCount = 3;
  rows[4].choice.item.optionCount = 1;
  rows[4].connector = "drawn";
  const catalog = source("slot", rows, true);
  const provider = member("Terrain provider");
  provider.choice.item.optionCount = 3;
  catalog.sections.set("up", [{ ...section("direct_options"), rows: [provider] }]);
  const groups = quickSections("slot", catalog, items);
  const matches = filterQuickSections(groups, { filter: "TErrain", leadsOnly: true });
  expect(matches).toHaveLength(1);
  expect(matches[0].complete).toBe(false);
  expect(matches[0].children).toHaveLength(1);
  expect(matches[0].entries.map((e) => e.title)).toEqual(["Terrain Stalker"]);
  expect(matches[0].entries).toEqual(matches[0].children[0].entries);
  expect(
    filterQuickSections(groups, { leadsOnly: true })[0].entries.map((e) => e.title),
  ).toEqual(["Terrain Stalker", "Other"]);
  const checked = new Set(groups[0].entries.map((e) => e.key));
  expect(filterQuickSections(groups, { checked })[0].entries).toEqual(
    groups[0].entries,
  );
});

it("keeps both steps of a provider's grant in the quick preview", () => {
  const first = member("Dedication feats").choice;
  const second = member("Herbalist Dedication").choice;
  if (first.kind !== "access" || second.kind !== "access")
    throw new Error("Expected offer routes");
  first.route.notes = ["First condition"];
  second.route.notes = ["Second condition"];
  const row = { choice: { ...second, variants: [first, second] } };
  const contents = { items: new Map([["slot", first.item]]), relations: new Map() };
  expect(
    projectQuickConnection(contents, "slot", "down", row)?.explanation.routes,
  ).toEqual([first.route, second.route]);
});
