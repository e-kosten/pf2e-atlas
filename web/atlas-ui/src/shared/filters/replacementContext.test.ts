import type { RuleGroupType, RuleType } from "react-querybuilder";
import { editorFixture, fieldFixture } from "../../test/fixtures";
import { PROGRESSION_FROM_CONDITION } from "./queryBuilder";
import { replacementContext } from "./replacementContext";

const editor = editorFixture([fieldFixture("kind"), fieldFixture("level", "number")]);
const kind = { field: "kind", operator: "in", value: ["character_advancement"] };
const level = { field: "level", operator: "eq", value: 2 };
const progress = {
  id: "p",
  field: PROGRESSION_FROM_CONDITION,
  operator: "direct",
  value: { recordKey: "", linkTypes: ["offers"] },
};
const group = (...rules: RuleGroupType["rules"]): RuleGroupType => ({
  combinator: "and",
  rules,
});
const kindFilter = { kind: "in" as const, field: "kind", values: kind.value };
const levelFilter = {
  kind: "compare" as const,
  field: "level",
  op: "eq" as const,
  value: 2,
};

it.each(["", "feats:example"])(
  "leaves all siblings when replacing Progression from %s",
  (recordKey) => {
    const row = { ...progress, value: { ...progress.value, recordKey } };
    const query = group(kind, { combinator: "or", rules: [level, level] }, group(row));
    const before = structuredClone(query);
    expect(replacementContext(query, [2, 0], row, editor)).toEqual({
      filter: {
        kind: "all_of",
        children: [
          kindFilter,
          { kind: "any_of", children: [levelFilter, levelFilter] },
        ],
      },
      fallback: kindFilter,
    });
    expect(query).toEqual(before);
  },
);

it("removes only the addressed range including its negation and preserves fixed scope once", () => {
  const range = {
    ...level,
    id: "range",
    operator: "between",
    value: [2, 5],
    meta: { atlasExcluded: true },
  };
  const query = group(range, level);
  expect(replacementContext(query, [0], range, editor, kindFilter)).toEqual({
    filter: {
      kind: "all_of",
      children: [kindFilter, { kind: "all_of", children: [levelFilter] }],
    },
    fallback: kindFilter,
  });
  expect(replacementContext(query, [1], level, editor)?.filter).toMatchObject({
    children: [
      {
        kind: "not",
        predicate: {
          kind: "all_of",
          children: [
            { op: "gte", value: 2 },
            { op: "lte", value: 5 },
          ],
        },
      },
    ],
  });
});

it("keeps Kind exclusions but never promotes an optional Kind or the edited Kind", () => {
  const excluded = { ...kind, value: ["skill_feat"], meta: { atlasExcluded: true } };
  expect(
    replacementContext(group(kind, excluded, level, progress), [3], progress, editor)
      ?.fallback,
  ).toEqual({
    kind: "all_of",
    children: [
      kindFilter,
      { kind: "not", predicate: { ...kindFilter, values: excluded.value } },
    ],
  });
  expect(replacementContext(group(kind, level), [0], kind, editor)).toEqual({
    filter: { kind: "all_of", children: [levelFilter] },
    fallback: null,
  });
  expect(
    replacementContext(
      group({ combinator: "or", rules: [kind, level] }, progress),
      [1],
      progress,
      editor,
    )?.fallback,
  ).toBeNull();
  expect(replacementContext(group(kind), [0], kind, editor)).toBeNull();
});

it("keeps broad editing for OR, negation, stale targets and invalid siblings", () => {
  const project = (query: RuleGroupType, rule: RuleType = progress) =>
    replacementContext(query, [1], rule, editor);
  const query = group(kind, progress);
  expect(project({ ...query, combinator: "or" })).toBeNull();
  expect(project({ ...query, not: true })).toBeNull();
  expect(project(query, { ...progress, id: "old" })).toBeNull();
  expect(project(group(kind))).toBeNull();
  expect(project(group({ ...level, value: "bad" }, progress))).toBeNull();
  const invalid = { ...level, value: "bad" };
  expect(project(group(kind, invalid), invalid)?.filter).toEqual({
    kind: "all_of",
    children: [kindFilter],
  });
});
