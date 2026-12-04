import type { RuleType } from "react-querybuilder";
import type { QueryPredicate } from "../../generated/atlas";
import { editorFixture, fieldFixture } from "../../test/fixtures";
import {
  companionCategoryField,
  compactCompanionSelection,
} from "./CompanionPrerequisiteInput";
import { decodeFilterUrl, encodeFilterUrl } from "./filterUrl";
import {
  builderPredicate,
  COMPANION_PREREQUISITES,
  predicateBuilder,
} from "./queryBuilder";

const fields = [
  fieldFixture(COMPANION_PREREQUISITES, "collection"),
  {
    ...fieldFixture(companionCategoryField),
    path: "category",
    scope: COMPANION_PREREQUISITES,
    choices: ["animal_companion", "familiar"],
  },
];
const category = editorFixture(fields).groups[0].fields[1];
const any: QueryPredicate = {
  kind: "exists",
  collection: COMPANION_PREREQUISITES,
  scope_id: "companion",
  predicate: { kind: "boolean_constant", value: true },
};
const animal: QueryPredicate = {
  kind: "compare",
  field: "category",
  op: "eq",
  value: "animal_companion",
};

it("omits a cleared row and preserves the explicit Any condition", () => {
  const restored = predicateBuilder(decodeFilterUrl(encodeFilterUrl(any)), fields);
  const row = restored.rules[0] as RuleType;
  expect(compactCompanionSelection(row.value, category)).toEqual({ value: "any" });
  expect(encodeFilterUrl(builderPredicate(restored, fields)!)).toBe(
    encodeFilterUrl(any),
  );
  const cleared = { ...row.value, rules: [] };
  expect(compactCompanionSelection(cleared, category)).toEqual({});
  expect(
    builderPredicate({ ...restored, rules: [{ ...row, value: cleared }] }, fields),
  ).toBeNull();
});

it("restores a guarded category and leaves a bare comparison to the generic editor", () => {
  const guarded: QueryPredicate = {
    ...any,
    predicate: {
      kind: "all_of",
      children: [animal, { kind: "state_match", field: "category", state: "value" }],
    },
  };
  const bare: QueryPredicate = { ...any, predicate: animal };
  for (const [predicate, selection] of [
    [guarded, { value: "animal_companion" }],
    [bare, undefined],
  ] as const) {
    const encoded = encodeFilterUrl(predicate);
    const restored = predicateBuilder(decodeFilterUrl(encoded), fields);
    expect(
      compactCompanionSelection((restored.rules[0] as RuleType).value, category),
    ).toEqual(selection);
    expect(encodeFilterUrl(builderPredicate(restored, fields)!)).toBe(encoded);
  }
});
