import { render, screen } from "@testing-library/react";
import type {
  AccessSelection,
  ProgressionAccessMechanismView,
  ProgressionAccessPoolKind,
  ProgressionConnectionScope,
  ProgressionFamilyDetails,
  ProgressionFeatGroupPool,
  ProgressionOutcomeSectionKind,
  ProgressionPathAccessKind,
  ProgressionAccessOccurrenceView,
  ProgressionRelatedSubjectView,
  ProgressionRequirementBody,
  ProgressionSubject,
} from "../../generated/atlas";
import { rootNavigation } from "./useReferenceReading";
import { ProgressionSections, type ListPart } from "./ProgressionListLayout";
import {
  accessSection,
  section,
  withOutcomes,
  orderSections,
  orderListSections,
  optionRulesFor,
  featSection,
  type SectionKind,
} from "./progressionSections";

it("shows the offered limit only when the active picker no longer shows it", () => {
  const fighter = "Fighter class feats";
  const limit = "Up to level 8";
  const subject = { kind: "pool" as const, key: "fighter" };
  const offer = {
    subject,
    title: "First daily feat",
    role: "pool" as const,
    witness: "first",
    step: {
      purpose: "class",
      provider: "classfeatures:flexibility",
      offer: "first",
      pool: "fighter",
      pool_title: fighter,
    },
    qualifications: [fighter, limit, "Once per day."],
  };
  const context = {
    target: subject,
    offer_maximum: 8,
    levels: [
      { key: "exact:2", title: "At level 2" },
      { key: "6", title: "Up to level 6" },
      { key: "8", title: limit },
    ],
  };
  expect(optionRulesFor(offer, { ...context, level: "8" }, [fighter, limit])).toEqual([
    "Once per day.",
  ]);
  for (const level of ["exact:2", "6"]) {
    expect(optionRulesFor(offer, { ...context, level })).toEqual([
      limit,
      "Once per day.",
    ]);
  }
});

// These fixtures define expected reading order independently of the production
// ranks. Extending a generated union requires a placement or a nested use.
function all<K extends string>() {
  return <const A extends readonly K[]>(
    ...values: A & (Exclude<K, A[number]> extends never ? unknown : never)
  ) => values;
}
const sections = all<SectionKind>()(
  "parent",
  "referenced_record",
  "previous_rank",
  "rank_increase",
  "prerequisites",
  "native_ancestry",

  "providers",
  "skill_choices",
  "companion_sources",
  "granted_by",
  "conditional_grants",
  "class_archetype_dedication",
  "class_features",
  "fixed_grants",
  "declared_grants",
  "outcomes",
  "facts",
  "required_by",
  "referenced_by",
  "contributes_to",
  "choices",
  "direct_options",
  "heritage_choice",
  "class_choices",
  "class_archetype_entries",
  "companion_access",
  "companion_choice",
  "selectable",
  "multiclass_feats",
  "class_feats",
  "ancestry_feats",
  "heritage_feats",
  "archetype_feats",
);
const outcomes = all<ProgressionOutcomeSectionKind>()(
  "providers",
  "skill_choices",
  "conditional_choices",
  "conditional_grants",
  "removed_by",
  "replaced_by",
  "proficiency_changes",
  "spellcasting_changes",
  "speed_changes",
  "familiar_ability_limits",
  "investment_limits",
  "granted_features",
  "proficiencies",
  "spellcasting",
  "senses",
  "languages",
  "speeds",
  "familiar_abilities",
  "invested_item_limit",
  "removed_features",
  "replaced_features",
  "feature_choices",
  "spell_choices",
);
// Both hosts share the same subject views. Only record roots have a
// family and catalogs. Requirements use their two direction pages instead.
// Pool kinds are section destinations. A class advancement table absorbs
// class_features, and the dedicated feat browsers replace matching pools.
const placement = {
  subjects: all<ProgressionSubject["kind"]>()(
    "record",
    "requirement",
    "choice",
    "pool",
  ),
  families: all<ProgressionFamilyDetails["kind"]>()(
    "heritage",
    "ancestry",
    "archetype",
    "class",
    "other",
  ),
  catalogs: all<ProgressionFeatGroupPool["kind"]>()(
    "class",
    "ancestry",
    "heritage",
    "archetype",
  ),
  pools: all<ProgressionAccessPoolKind>()(
    "class_archetype_dedication",
    "class_features",
    "fixed_grants",
    "class_choices",
    "class_archetype_entries",
    "selectable",
    "multiclass_feats",
    "class_feats",
    "archetype_feats",
  ),
  // Read scopes never create headings. Records provide offers and grants,
  // native ancestry supplies entry, and outcomes, companion and declared
  // links are split below. Requirements, references and rank changes supply
  // conditions, context or dependents for List and graph inspection.
  scopes: all<ProgressionConnectionScope>()(
    "records",
    "native_ancestry",
    "declared_grants",
    "outcomes",
    "companion_access",
    "requirements",
    "references",
    "rank_changes",
  ),
  // Requirement bodies live inside prerequisites, residual requirements
  // and graph expressions, never as independent sections. All/any nest;
  // unresolved text stays literal and a linked leaf keeps its typed target.
  requirements: all<ProgressionRequirementBody["kind"]>()(
    "all_of",
    "any_of",
    "authored_text",
    "unavailable",
    "record",
    "proficiency",
    "distinct_skills",
    "attribute_minimum",
    "casting",
    "companion",
    "condition",
    "class_is",
  ),
};
// Synthetic occurrences exercise the same section policy as record and
// requirement Lists and the inspector. Keep expected destinations independent
// of labels, server order, and the production sort priorities.
const selections = {
  general_feat: { kind: "general_feat", level: 1, distinct_on_repeat: true },
  own_class_feat: { kind: "own_class_feat", level: 1 },
  applicable_ancestry_feat: { kind: "applicable_ancestry_feat", level: 1 },
  adopted_ancestry_feat: {
    kind: "adopted_ancestry_feat",
    requires_gm_ruling: true,
  },
  elf_heritage: { kind: "elf_heritage", requires_existing_features: true },
  multiclass_dedication: {
    kind: "multiclass_dedication",
    level: 2,
    waive_attributes_if_aiuvarin: true,
    waive_prior_archetype_lock: true,
  },
  daily_fighter_feat: {
    kind: "daily_fighter_feat",
    pick: 1,
    maximum_level: 8,
    may_use_first_pick: false,
    expires_at_next_daily_preparations: true,
  },
} satisfies {
  [K in AccessSelection["kind"]]: Extract<AccessSelection, { kind: K }>;
};
const mechanisms = {
  class_feat: [{ kind: "class_feat" }, "offer", "class_feats"],
  ancestry_feat: [
    { kind: "ancestry_feat", trait_key: "elf" },
    "offer",
    "ancestry_feats",
  ],
  archetype_feat: [
    { kind: "archetype_feat", skill_feat: false },
    "offer",
    "archetype_feats",
  ],
  multiclass_feat: [
    {
      kind: "multiclass_feat",
      selector: {
        class: "fighter",
        dedication: "dedication",
        occurrence_id: "selector",
        selector_level: 4,
        authored_notes: [],
        excluded_traits: [],
        facts: [],
        repeatable: false,
        evidence: {
          kind: "multiclass_selector",
          location: {
            record: "provider",
            field: "/system/rules/0",
            embedded_path: [],
          },
        },
      },
    },
    "offer",
    "multiclass_feats",
  ],
  scheduled_grant: [{ kind: "scheduled_grant" }, "grant", "class_features"],
  fixed_grant: [{ kind: "fixed_grant" }, "grant", "fixed_grants"],
  declared_grant: [{ kind: "declared_grant" }, "declared_grant", "declared_grants"],
  required_dedication: [
    { kind: "required_dedication" },
    "required_dedication",
    "class_archetype_dedication",
  ],
  class_choice: [{ kind: "class_choice" }, "offer", "class_choices"],
  build_choice: [{ kind: "build_choice", picks: 2 }, "offer", "direct_options"],
  class_archetype_choice: [
    { kind: "class_archetype_choice" },
    "offer",
    "class_archetype_entries",
  ],
  selectable: [
    { kind: "selectable", selection: selections.general_feat },
    "offer",
    "selectable",
  ],
} satisfies {
  [K in ProgressionAccessMechanismView["kind"]]: [
    Extract<ProgressionAccessMechanismView, { kind: K }>,
    ProgressionAccessOccurrenceView["kind"],
    SectionKind,
  ];
};
const related = {
  rank_increase: [{ kind: "rank_increase" }, "previous_rank", "rank_increase"],
  reference: [{ kind: "reference" }, "referenced_record", "referenced_by"],
  heritage_choice: [{ kind: "heritage_choice" }, "parent", "heritage_choice"],
  companion_choice: [
    { kind: "companion_choice", choice: { kind: "choice" } },
    "companion_sources",
    "companion_choice",
  ],
  companion_access: [
    {
      kind: "companion_access",
      companion_provider: {
        title: "Familiar",
        navigation: rootNavigation("feats-srd:7y1BCJLrdk9mKXlc"),
      },
    },
    "providers",
    "companion_access",
  ],
  effect: [
    {
      kind: "effect",
      outcome: {
        effect: {
          kind: "receive",
          value: {
            field: "system",
            lane: "outcome",
            role: "conditional",
            target: "feature",
          },
        },
        timing: { trigger: "acquisition", earliest_level: null },
        selection: "fixed",
        presentation: {
          group_id: "grant",
          order: 0,
          layout: { kind: "single" },
          heading: { kind: "granted_features", label: "Same" },
          reverse_heading: { kind: "conditional_grants", label: "Same" },
        },
      },
    },
    "conditional_grants",
    "outcomes",
  ],
} satisfies {
  [K in ProgressionPathAccessKind["kind"]]: [
    Extract<ProgressionPathAccessKind, { kind: K }>,
    SectionKind,
    SectionKind,
  ];
};

it("maps each related subject by direction, including incoming and outgoing effect headings", () => {
  for (const [fields, incoming, outgoing] of Object.values(related)) {
    const route: ProgressionRelatedSubjectView = {
      ...fields,
      id: "related",
      label: "Same",
      level: null,
      evidence: null,
    };
    expect(accessSection(route, true).kind, fields.kind).toBe(incoming);
    const result = accessSection(route, false);
    expect(result.kind, fields.kind).toBe(outgoing);
    if (fields.kind === "effect") expect(result.outcome).toBe("granted_features");
  }
});

const occurrence = {
  id: "occurrence",
  provider: "source",
  target: "target",
  label: "Same",
};
it("places each record mechanism by direction and separates native ancestry from reverse routes and trait pools", () => {
  for (const [mechanism, kind, outgoing] of Object.values(mechanisms)) {
    const route = { ...occurrence, mechanism, kind };
    expect(accessSection(route, false).kind, mechanism.kind).toBe(outgoing);
    expect(accessSection(route, true).kind, mechanism.kind).toBe(
      kind === "declared_grant" ? "granted_by" : "providers",
    );
    if (mechanism.kind === "ancestry_feat") {
      expect(accessSection(route, true, undefined, true).kind).toBe("native_ancestry");
      expect(
        accessSection(route, false, {
          details: { kind: "heritage", versatile: true },
          feat_pools: [
            {
              label: "Elf",
              level_kind: "printed",
              pool: { kind: "heritage", trait_key: "elf" },
              selections: [{ kind: "any" }],
            },
          ],
        }),
      ).toMatchObject({
        kind: "heritage_feats",
        key: '["heritage_feats","elf"]',
      });
    }
  }
});

it("keeps selection restrictions with the row and identifies the ancestry decision separately", () => {
  for (const selection of Object.values(selections)) {
    const route: ProgressionAccessOccurrenceView = {
      ...occurrence,
      kind: "offer",
      mechanism: { kind: "selectable", selection },
    };
    expect(accessSection(route, true).kind).toBe("providers");
    expect(accessSection(route, false)).toMatchObject({
      kind: "selectable",
      title:
        selection.kind === "adopted_ancestry_feat"
          ? "Ancestry feat access"
          : "Possible choices",
    });
  }
});

it("orders every section, pool and outcome by role independently of source and label order", () => {
  for (const variants of Object.values(placement))
    expect(new Set<string>(variants).size).toBe(variants.length);
  for (const expected of [sections, placement.pools]) {
    const input = [...expected].reverse().map((k) => section(k, "Same title"));
    expect(orderSections(input).map((v) => v.kind)).toEqual(expected);
    expect(input[0].kind).toBe(expected[expected.length - 1]);
  }
  const pages = [...outcomes].reverse().map((kind) => ({
    source_notes: [
      {
        heading: { kind, label: "Same title" },
        text: kind,
        location: {
          record: "source",
          embedded_path: [],
          field: "/system/rules/0",
        },
      },
    ],
  }));
  const groups = withOutcomes([], pages);
  expect(groups.flatMap((g) => g.notes ?? [])).toEqual(outcomes);
  expect(
    orderSections([...groups, section("required_by"), section("class_choices")])
      .slice(-4)
      .map((g) => g.key),
  ).toEqual([
    "required_by",
    "class_choices",
    "outcomes/feature_choices",
    "outcomes/spell_choices",
  ]);
});
it("merges only matching jumps and keeps focus through late insertions and same-title pools", () => {
  const providers: ListPart = {
    ...section("providers"),
    body: <button>Existing provider</button>,
  };
  const pools = ["first", "second"].map((trait_key) => ({
    ...featSection({ kind: "heritage", trait_key }, "Same"),
    body: trait_key,
  }));
  const parts = [...pools, providers, { ...section("required_by"), body: "Dependent" }];
  const { rerender } = render(<ProgressionSections parts={parts} />);
  const existing = screen.getByRole("button");
  existing.focus();
  rerender(
    <ProgressionSections
      parts={[
        ...parts,
        { ...section("providers"), stream: "another", body: "Additional" },
        { ...section("native_ancestry"), body: "Native" },
      ]}
    />,
  );
  expect(screen.getAllByRole("heading").map((h) => h.textContent)).toEqual([
    "Required by",
    "Same feats",
    "Same feats",
    "Ancestry access",
    "Available through",
  ]);
  expect(screen.getByRole("region", { name: "Available through" })).toHaveTextContent(
    "Additional",
  );
  expect(existing).toHaveFocus();
});

it("places all the acquisition routes after forward relationships in List", () => {
  const expected = all<SectionKind>()(
    "parent",
    "referenced_record",
    "previous_rank",
    "prerequisites",
    "class_archetype_dedication",
    "class_features",
    "fixed_grants",
    "declared_grants",
    "outcomes",
    "facts",
    "rank_increase",
    "required_by",
    "referenced_by",
    "contributes_to",
    "choices",
    "direct_options",
    "heritage_choice",
    "class_choices",
    "class_archetype_entries",
    "companion_access",
    "companion_choice",
    "selectable",
    "multiclass_feats",
    "class_feats",
    "ancestry_feats",
    "heritage_feats",
    "archetype_feats",
    "native_ancestry",
    "providers",
    "skill_choices",
    "companion_sources",
    "granted_by",
    "conditional_grants",
  );
  const input = [...sections].reverse().map((kind) => section(kind, "Same"));
  expect(orderListSections(input, false).map((v) => v.kind)).toEqual(expected);
  const effects = all<ProgressionOutcomeSectionKind>()(
    "granted_features",
    "proficiencies",
    "spellcasting",
    "senses",
    "languages",
    "speeds",
    "familiar_abilities",
    "invested_item_limit",
    "removed_features",
    "replaced_features",
    "removed_by",
    "replaced_by",
    "proficiency_changes",
    "spellcasting_changes",
    "speed_changes",
    "familiar_ability_limits",
    "investment_limits",
    "feature_choices",
    "spell_choices",
    "providers",
    "skill_choices",
    "conditional_choices",
    "conditional_grants",
  );
  expect(
    orderListSections(
      outcomes.map((outcome) => ({ kind: "outcomes" as const, outcome })),
      false,
    ).map((v) => v.outcome),
  ).toEqual(effects);
});

it("keeps path controls before alternative sources as options change, but leads with required selection", () => {
  const providers = { ...section("providers"), body: "Choose a source" };
  const options = { ...section("direct_options"), body: "Pick one" };
  const facts = { ...section("facts"), body: "Current fact" };
  const renderParts = (parts: ListPart[], selectSource = false) => (
    <ProgressionSections
      parts={parts}
      selectSource={selectSource}
      beforeOptions={<button>Edit path</button>}
    />
  );
  const { rerender, container } = render(renderParts([providers, options, facts]));
  const edit = screen.getByRole("button");
  edit.focus();
  expect(container).toHaveTextContent(
    /Current factEdit pathOptionsPick oneAvailable through/,
  );
  rerender(renderParts([providers, facts]));
  expect(container).toHaveTextContent(/Current factEdit pathAvailable through/);
  expect(edit).toHaveFocus();
  rerender(renderParts([facts, providers], true));
  expect(container).toHaveTextContent(
    /Choose a sourceCharacter factsCurrent factEdit path/,
  );
});
