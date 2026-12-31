import type { RuleGroupType, RuleType } from "react-querybuilder";
import { fieldFixture } from "../../test/fixtures";
import type { QueryPredicate } from "../../generated/atlas";
import {
  compactCastingSelection,
  castingModeQuery,
  castingSpellQuery,
} from "./prerequisiteRules";
import { decodeFilterUrl, encodeFilterUrl } from "./filterUrl";
import {
  builderPredicate,
  CASTING_PREREQUISITES,
  predicateBuilder,
} from "./queryBuilder";

const requirement = CASTING_PREREQUISITES + "[].requirement";
const spell = CASTING_PREREQUISITES + "[].spell";
const access = CASTING_PREREQUISITES + "[].access";
const fields = [
  fieldFixture(CASTING_PREREQUISITES, "collection"),
  { ...fieldFixture(requirement), path: "requirement", scope: CASTING_PREREQUISITES },
  { ...fieldFixture(spell), path: "spell", scope: CASTING_PREREQUISITES },
  { ...fieldFixture(access), path: "access", scope: CASTING_PREREQUISITES },
];
function group(rules: RuleType[]): RuleGroupType {
  return { combinator: "and", rules };
}

it("applies a casting condition only after an explicit mode and required spell choice", () => {
  const empty = group([
    { field: CASTING_PREREQUISITES, operator: "exists", value: group([]) },
  ]);
  expect(builderPredicate(empty, fields)).toBeNull();
  const blank = group([
    {
      field: CASTING_PREREQUISITES,
      operator: "exists",
      value: group([{ field: spell, operator: "eq", value: "" }]),
    },
  ]);
  expect(builderPredicate(blank, fields)).toBeNull();
  const any: QueryPredicate = {
    kind: "exists",
    collection: CASTING_PREREQUISITES,
    scope_id: "any",
    predicate: { kind: "boolean_constant", value: true },
  };
  const decoded = decodeFilterUrl(encodeFilterUrl(any));
  const restored = predicateBuilder(decoded, fields);
  expect(compactCastingSelection((restored.rules[0] as RuleType).value)?.mode).toBe(
    "any",
  );
  expect(encodeFilterUrl(builderPredicate(restored, fields)!)).toBe(
    encodeFilterUrl(any),
  );
});

it("restores Any named spell as an authored requirement kind without a selected spell", () => {
  const predicate: QueryPredicate = {
    kind: "exists",
    collection: CASTING_PREREQUISITES,
    scope_id: "named",
    predicate: {
      kind: "compare",
      field: "requirement",
      op: "eq",
      value: "named_spell",
    },
  };
  const encoded = encodeFilterUrl(predicate);
  const restored = predicateBuilder(decodeFilterUrl(encoded), fields);
  expect(compactCastingSelection((restored.rules[0] as RuleType).value)).toEqual({
    mode: "named",
  });
  expect(encodeFilterUrl(builderPredicate(restored, fields)!)).toBe(encoded);
});

it("restores exact spell and access together and preserves other valid collection expressions", () => {
  const named: QueryPredicate = {
    kind: "exists",
    collection: CASTING_PREREQUISITES,
    scope_id: "specific",
    predicate: {
      kind: "all_of",
      children: [
        { kind: "compare", field: "spell", op: "eq", value: "test:0000000000000001" },
        { kind: "state_match", field: "spell", state: "value" },
        { kind: "compare", field: "access", op: "eq", value: "in_repertoire" },
        { kind: "state_match", field: "access", state: "value" },
      ],
    },
  };
  const encoded = encodeFilterUrl(named);
  const restored = predicateBuilder(decodeFilterUrl(encoded), fields);
  const members = (restored.rules[0] as RuleType).value;
  expect(compactCastingSelection(members)).toMatchObject({
    mode: "spell",
    spell: { value: "test:0000000000000001" },
    access: "in_repertoire",
  });
  expect(encodeFilterUrl(builderPredicate(restored, fields)!)).toBe(encoded);
  expect(compactCastingSelection({ ...members, combinator: "or" })).toBeUndefined();
});

it("keeps the spell clause identity when adding or clearing guards and drops access on a mode change", () => {
  const draft = castingModeQuery(group([]), "spell");
  expect(draft.rules[0].id).toEqual(expect.any(String));
  const chosen = castingSpellQuery(draft, "spells:shield", "granted");
  expect(compactCastingSelection(chosen)).toMatchObject({
    spell: { id: draft.rules[0].id, value: "spells:shield" },
    access: "granted",
  });
  const cleared = castingSpellQuery(chosen, "");
  expect(cleared).toEqual(draft);
  expect(compactCastingSelection(castingModeQuery(chosen, "slots"))).toEqual({
    mode: "slots",
  });
});
