import { expect, it } from "vitest";
import type {
  ProgressionAccessOccurrenceView,
  ProgressionLinkView,
  SpellRule,
} from "../../generated/atlas";
import { inspectorGroups, type InspectedChoice } from "./progressionGraphInspection";
import { linkItem, type GraphDirection, type GraphItem } from "./progressionGraphModel";
import {
  cardContext,
  connectionRole,
  describeAccess,
} from "./progressionGraphPresentation";
import { quickSections, filterQuickSections } from "./progressionQuickChoices";
import { atLevel } from "./spellInspection";

const root = { kind: "record", record_key: "root" } as const;
const record: GraphItem = { kind: "record", label: "Root", target: root };

function picker(
  rows: InspectedChoice[],
  direction: GraphDirection = "down",
  subject = record,
  rankOffers?: ProgressionLinkView[],
) {
  const items = new Map([["root", subject]]);
  const sections = inspectorGroups(
    "root",
    direction,
    { items, relations: new Map() },
    [],
    rows,
  );
  return quickSections(
    "root",
    {
      owner: root,
      rankOffers,
      sections: new Map([[direction, sections]]),
      complete: new Set(sections.map((section) => section.key)),
      ambiguous: false,
      pending: false,
      retry: [],
    },
    items,
  );
}

function rankOffer(rank: number, onward: number, provider = "Wizard Spellcasting") {
  const id = provider + rank;
  const label = rank ? "Rank " + rank + " arcane spells" : "Arcane cantrips";
  const action: ProgressionLinkView = {
    role: "pool",
    subject: { kind: "pool", key: "arcane" },
    title: "Original full offering",
    witness: id,
    visit_scope: id,
    step: {
      offer: id,
      pool: id,
      provider,
      purpose: "book",
      spell: {
        address: id,
        cadence: "",
        series: "book",
        summary: "Add 2 spells.",
        structural_count: 134,
        conditional_candidates: 0,
        source: {
          field: "spellbook",
          written: "",
          archetype: null,
          journal: null,
          level: null,
          mode: null,
          tradition: "arcane",
          effect: {
            kind: "rule",
            rule: {
              limit: { kind: "none" },
              pool: { kind: "common_or_access" },
              origin: { kind: "class", tradition: "arcane" },
              change: { kind: "book" },
              amount: { kind: "choose", minimum: 2, maximum: 2, distinct: true },
              cast_rank: { kind: "unspecified" },
              learned_rank: rank
                ? { kind: "through", maximum: rank }
                : { kind: "cantrip" },
              listed_rank: { kind: "unspecified" },
              slot_rank: { kind: "unspecified" },
              recipient: { kind: "caster" },
              duration: { kind: "lasting" },
              trigger: { kind: "level" },
            },
          },
        },
        graph: {
          rank,
          onward,
          label,
          provider,
          group: "Spellbook",
          details: [],
          timing: rank === 3 ? "From level 5" : "From level 1",
        },
      },
    },
  };
  return {
    choice: {
      id,
      kind: "access",
      source: "root",
      target: id,
      item: linkItem(action),
      label,
      action,
      route: {
        kind: "build_link",
        role: "pool",
        id,
        label: "Collection",
        level: null,
        evidence: null,
      },
    },
  } satisfies InspectedChoice;
}

it("places a delayed slot at the provider level and keeps acquisition separate", () => {
  const delayed = rankOffer(2, 0).choice.action;
  const spell = delayed.step!.spell!;
  spell.trigger = {
    ...spell.source,
    level: 6,
    effect: { kind: "spell_slot", rank: 2, count: 1 },
  };
  spell.scheduled_level = 8;
  delete spell.graph;
  const acquisition = rankOffer(1, 0).choice.action;
  const third = rankOffer(3, 0).choice.action;
  third.step!.spell!.scheduled_level = 8;
  const links = [acquisition, delayed, third];
  expect(atLevel(links, null)).toEqual([acquisition]);
  expect(atLevel(links, 6)).toEqual([]);
  expect(atLevel(links, 8)).toEqual([delayed, third]);
  expect(linkItem(delayed).label).toBe("Level 8 · Add 2 spells.");
});

it("orders rank choices, counts onward spells separately and keeps exact reverse sources", () => {
  const third = rankOffer(3, 2);
  const first = rankOffer(1, 6);
  const cantrips = rankOffer(0, 6);
  const sixth = rankOffer(6, 0);
  const [group] = picker([third, first, sixth, cantrips]);
  expect(group.heading).toBe("Spellbook");
  expect(group.entries.map((e) => e.title)).toEqual([
    "Arcane cantrips",
    "Rank 1 arcane spells",
    "Rank 3 arcane spells",
  ]);
  expect(group.entries[2]).toMatchObject({
    details: "From level 5",
    leadsTo: "2 spells used in prerequisites",
  });
  expect(cardContext(third.choice.item)).toBe("From level 5");
  const [reverse] = picker([third, rankOffer(3, 1, "Basic Wizard Spellcasting")], "up");
  expect(reverse.heading).toBe("Spellbook choices");
  expect(reverse.entries.map((e) => e.title)).toEqual([
    "Wizard Spellcasting",
    "Basic Wizard Spellcasting",
  ]);
  expect(reverse.entries[1].leadsTo).toBe("1 spell used in prerequisites");
  expect(picker([sixth], "up")[0].entries[0].leadsTo).toBeUndefined();
});

it("keeps scoped searches in rank order outside edits for drawn and terminal ranks", () => {
  const third = rankOffer(3, 2);
  const sixth = rankOffer(6, 0);
  const first = rankOffer(1, 6);
  const offers = [sixth, third, first, sixth].map((row) => row.choice.action);
  const sections = picker(
    [{ ...first, connector: "drawn" }, third],
    "down",
    record,
    offers,
  );
  const [group] = sections;
  expect(group.direct.map((entry) => entry.browse)).toEqual([
    first.choice.action,
    third.choice.action,
    sixth.choice.action,
  ]);
  expect(group.drawn).toBe(1);
  expect(group.entries.map((entry) => entry.title)).toEqual(["Rank 3 arcane spells"]);
  expect(filterQuickSections(sections, { filter: "rank 6" })[0].entries).toEqual([]);
  for (const criteria of [
    { leadsOnly: true },
    { additionsOnly: true },
    { checked: new Set([group.entries[0].key]) },
  ]) {
    expect(filterQuickSections(sections, criteria)[0].direct).toEqual(group.entries);
  }
  const terminal = picker([], "down", record, [sixth.choice.action]);
  expect(terminal[0].direct).toMatchObject([{ title: "Rank 6 arcane spells" }]);
  expect(terminal[0].entries).toEqual([]);
  expect(filterQuickSections(terminal, { additionsOnly: true })).toEqual([]);
  expect(picker([], "up", record, offers)).toEqual([]);
});

it("uses one prerequisite section for current members even at different printed ranks", () => {
  const rows = ["Fireball", "Vampiric Feast"].map(
    (label, memberLevel) =>
      ({
        choice: {
          id: label,
          label,
          kind: "access",
          source: "root",
          target: label,
          item: { kind: "record", label },
          memberLevel,
          route: {
            id: label,
            kind: "build_link",
            label: "Member",
            role: "membership",
            level: null,
            evidence: null,
          },
        },
      }) satisfies InspectedChoice,
  );
  const [section] = picker(rows, "down", rankOffer(3, 2).choice.item);
  expect(section.heading).toBe("Spells used in prerequisites");
  expect(section.children).toHaveLength(0);
  expect(section.direct).toHaveLength(2);
});

function award(
  target: string,
  limit: "initial_school" | "advanced_school" | "curriculum" = "curriculum",
  rank = 3,
) {
  const selection = limit === "curriculum";
  const level = selection ? 5 : limit === "initial_school" ? 1 : 8;
  const rule: SpellRule = {
    limit: { kind: selection ? "none" : limit },
    pool: { kind: selection ? "curriculum" : "named" },
    origin: { kind: "class", tradition: "arcane" },
    change: { kind: selection ? "book" : "focus" },
    amount: { kind: "choose", minimum: 1, maximum: 1, distinct: true },
    cast_rank: { kind: "unspecified" },
    learned_rank: { kind: "exact", rank },
    listed_rank: { kind: "exact", rank },
    slot_rank: { kind: "unspecified" },
    recipient: { kind: "caster" },
    duration: { kind: "lasting" },
    trigger: { kind: "acquisition" },
  };
  const label = selection
    ? "Curriculum choice · Rank " + rank
    : limit === "initial_school"
      ? "Initial school spell"
      : "Requires Advanced School Spell";
  const route: ProgressionAccessOccurrenceView = {
    id: target,
    kind: "grant",
    label,
    provider: "school",
    target,
    route_level: { kind: selection ? "offered" : "granted", level },
    mechanism: { kind: "fixed_grant" },
    award: {
      receipt: {
        role: selection ? "offer" : "automatic",
        lane: "fixed",
        field: "school",
        target,
        spell: selection
          ? {
              kind: "curriculum",
              tradition: "arcane",
              pool: rule.pool,
              rank: rule.listed_rank,
            }
          : { kind: "rule", rule },
      },
      spell_picker_heading: selection ? "Curriculum" : "School spells",
      spell_class: "Wizard",
      timing: { trigger: "acquisition", earliest_level: level },
      ...(selection
        ? {
            spell_budget: "budget" + rank,
            spell_group: "Rank " + rank + " · Level 5 · Choose 1",
            spell_selection: {
              owner: "school",
              field: "school",
              pool: rule.pool,
              rank: rule.listed_rank,
            },
          }
        : {}),
    },
  };
  return {
    choice: {
      id: target,
      label: target,
      kind: "access",
      source: "school",
      target,
      item: { kind: "record", label: target },
      route,
    },
  } satisfies InspectedChoice;
}

it("keeps both members of one curriculum choice drawable beside initial and conditional school spells", () => {
  const fireball = award("Fireball"),
    earthbind = award("Earthbind");
  const advanced = award("Energy Absorption", "advanced_school");
  const initial = award("Force Bolt", "initial_school");
  const groups = picker([fireball, advanced, initial, earthbind]);
  const curriculum = groups.find((g) => g.heading === "Curriculum")!;
  expect(curriculum.children.map((g) => g.heading)).toEqual([
    "Rank 3 · Level 5 · Choose 1",
  ]);
  expect(curriculum.entries.map((e) => e.title)).toEqual(["Fireball", "Earthbind"]);
  const [after] = picker([{ ...fireball, connector: "line" }, earthbind]);
  expect(after.drawn).toBe(1);
  expect(after.entries[0].key).toBe(curriculum.entries[1].key);
  expect(filterQuickSections(groups, { filter: "Rank 3" })[0].entries).toHaveLength(2);
  const spells = groups.find((g) => g.heading === "School spells")!;
  expect(spells.entries.map((e) => e.details)).toEqual([
    "Initial school spell · Wizard level 1",
    "Requires Advanced School Spell · Wizard level 8",
  ]);
  expect(connectionRole(advanced.choice.route)).toBe("conditional_grant");
  expect(connectionRole(initial.choice.route)).toBe("grant");
  expect(connectionRole(fireball.choice.route)).toBe("offer");
  expect(describeAccess("Battle Magic", fireball.choice.route, "Fireball")).toContain(
    "Curriculum choice",
  );
});

it("distinguishes incoming curriculum choices, repertoire grants and cleric list access", () => {
  const school = award("Battle Magic");
  const wave = award("The Oscillating Wave");
  const deity = award("Deity");
  wave.choice.route.label = "Psychic repertoire · Rank 3";
  wave.choice.route.award = {
    spell_picker_heading: "Repertoire grants",
    spell_class: "Psychic",
    timing: { trigger: "level", earliest_level: 5 },
    receipt: {
      role: "automatic",
      lane: "fixed",
      field: "mind",
      target: "Fireball",
      spell: { kind: "repertoire", rank: 3 },
    },
  };
  deity.choice.route.label = "Cleric spell list · Rank 3";
  deity.choice.route.kind = "offer";
  deity.choice.route.mechanism = { kind: "declared_grant" };
  delete deity.choice.route.route_level;
  deity.choice.route.award = {
    spell_picker_heading: "Cleric spell list",
    timing: { trigger: "acquisition", earliest_level: null },
    receipt: {
      role: "offer",
      lane: "declared",
      field: "spells",
      target: "Fireball",
      spell: { kind: "cleric_list", rank: 3 },
    },
  };
  const groups = picker([school, wave, deity], "up");
  expect(groups.map((g) => g.heading)).toEqual([
    "Curriculum choices",
    "Repertoire grants",
    "Cleric spell list",
  ]);
  expect(groups[0].entries[0].details).toContain("Wizard level 5");
  expect(groups[0].entries[0].details).not.toContain("Grant");
});
