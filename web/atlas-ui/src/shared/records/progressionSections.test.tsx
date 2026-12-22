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
  ProgressionRequirementBody,
  ProgressionSubject,
} from "../../generated/atlas";
import { ProgressionSections, type ListPart } from "./ProgressionListLayout";
import {
  section,
  withOutcomes,
  orderSections,
  featSection,
  type SectionKind,
} from "./progressionSections";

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
  "required_by",
  "referenced_by",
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
);
const placement = {
  subjects: all<ProgressionSubject["kind"]>()("record", "requirement"),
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
  mechanisms: all<ProgressionAccessMechanismView["kind"]>()(
    "class_feat",
    "ancestry_feat",
    "archetype_feat",
    "multiclass_feat",
    "scheduled_grant",
    "fixed_grant",
    "declared_grant",
    "required_dedication",
    "class_choice",
    "class_archetype_choice",
    "selectable",
  ),
  related: all<ProgressionPathAccessKind["kind"]>()(
    "rank_increase",
    "effect",
    "reference",
    "heritage_choice",
    "companion_choice",
    "companion_access",
  ),
  selections: all<AccessSelection["kind"]>()(
    "general_feat",
    "own_class_feat",
    "applicable_ancestry_feat",
    "adopted_ancestry_feat",
    "elf_heritage",
    "multiclass_dedication",
    "daily_fighter_feat",
  ),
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
        location: { record: "source", embedded_path: [], field: "/system/rules/0" },
      },
    ],
  }));
  const groups = withOutcomes([], pages);
  expect(groups.flatMap((g) => g.notes ?? [])).toEqual(outcomes);
  expect(
    orderSections([...groups, section("required_by"), section("class_choices")])
      .slice(-3)
      .map((g) => g.key),
  ).toEqual(["required_by", "class_choices", "outcomes/feature_choices"]);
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
    "Ancestry access",
    "Available through",
    "Required by",
    "Same feats",
    "Same feats",
  ]);
  expect(screen.getByRole("region", { name: "Available through" })).toHaveTextContent(
    "Additional",
  );
  expect(existing).toHaveFocus();
});
