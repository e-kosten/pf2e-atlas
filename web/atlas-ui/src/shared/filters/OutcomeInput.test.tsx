import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import type { RuleGroupType } from "react-querybuilder";
import { editorFixture, fieldFixture } from "../../test/fixtures";
import { decodeFilterUrl, encodeFilterUrl } from "./filterUrl";
import { compactOutcome, OutcomeInput } from "./OutcomeInput";
import {
  builderPredicate,
  predicateBuilder,
  PROFICIENCY_GRANTS,
  PROGRESSION_EFFECTS,
} from "./queryBuilder";
import { DEFAULT_SEARCH_STATE } from "./searchState";

const member = (path: string, label: string, choices: string[] = []) => ({
  ...fieldFixture(
    PROFICIENCY_GRANTS + "[]." + path,
    path === "level" ? "number" : "string",
    label,
  ),
  path,
  scope: PROFICIENCY_GRANTS,
  choices,
});
const fields = [
  fieldFixture(PROFICIENCY_GRANTS, "collection", "Grants proficiency"),
  member("subject", "Proficiency", ["deception", "diplomacy"]),
  {
    ...member("rank", "Granted rank", ["expert", "master"]),
    operators: ["eq", "gte", "lte"],
  },
  member("duration", "Duration", ["temporary", "permanent"]),
  member("selection", "Selection", ["fixed", "named"]),
  member("level", "Effect level"),
];
const editor = editorFixture(fields);
const provider = (value: RuleGroupType, id = "grant") => ({
  id,
  field: PROFICIENCY_GRANTS,
  operator: "exists",
  value,
});

it("edits one possible outcome and restores repeated grants from the URL", async () => {
  let current: RuleGroupType = { combinator: "and", rules: [] };
  function Harness() {
    const [query, setQuery] = useState(current);
    return (
      <OutcomeInput
        field={editor.groups[0].fields[0]}
        editor={editor}
        query={query}
        excluded={false}
        canAddFacet
        onChange={(next) => {
          current = next;
          setQuery(next);
        }}
        workspace={{
          search: DEFAULT_SEARCH_STATE,
          setSearch: vi.fn(),
          filterEditor: editor,
          filterCountsEnabled: false,
        }}
      />
    );
  }
  render(
    <QueryClientProvider client={new QueryClient()}>
      <Harness />
    </QueryClientProvider>,
  );
  const predicate = () =>
    builderPredicate({ combinator: "and", rules: [provider(current)] }, fields);
  expect(predicate()).toBeNull();
  async function choose(name: string, value: string) {
    fireEvent.mouseDown(screen.getByRole("combobox", { name }));
    fireEvent.click(
      await screen.findByText(value, {
        selector:
          ".ant-select-item-option-content, .ant-select-item-option-content span",
      }),
    );
  }
  await choose("Proficiency", "deception");
  await choose("Granted rank", "expert");
  expect(current.rules[1]).toMatchObject({ operator: "eq", value: "expert" });
  const rankId = current.rules[1].id;
  await choose("Granted rank comparison", "gte");
  expect(current.rules[1].id).toBe(rankId);
  for (const label of ["Selection", "Duration", "Effect level"]) {
    expect(screen.queryByLabelText(label)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Add " + label.toLowerCase() }));
    expect(
      screen.getByLabelText(
        label === "Effect level" ? "Effect level comparison" : label,
      ),
    ).toHaveFocus();
    expect(current.rules).toHaveLength(2);
  }
  await choose("Selection", "named");
  await choose("Duration", "permanent");
  fireEvent.change(screen.getByRole("textbox", { name: "Effect level" }), {
    target: { value: "7" },
  });
  expect(predicate()).toMatchObject({
    kind: "all_of",
    children: [
      {
        kind: "exists",
        collection: PROFICIENCY_GRANTS,
        predicate: {
          kind: "all_of",
          children: [
            { field: "subject", op: "eq", value: "deception" },
            { field: "rank", op: "gte", value: "expert" },
            { field: "selection", op: "eq", value: "named" },
            { field: "duration", op: "eq", value: "permanent" },
            { field: "level", op: "eq", value: 7 },
          ],
        },
      },
    ],
  });
  const other = provider(
    {
      combinator: "and",
      rules: [{ field: fields[1].id, operator: "eq", value: "diplomacy" }],
    },
    "second",
  );
  const encoded = encodeFilterUrl(
    builderPredicate({ combinator: "and", rules: [provider(current), other] }, fields)!,
  );
  const decoded = predicateBuilder(decodeFilterUrl(encoded), fields);
  expect(decoded.rules).toHaveLength(2);
  expect(encodeFilterUrl(builderPredicate(decoded, fields)!)).toBe(encoded);
});

it("preserves complex alternatives and range constraints in the nested builder", () => {
  const rank = { field: fields[2].id, operator: "gte", value: "expert" };
  expect(compactOutcome(PROFICIENCY_GRANTS, { combinator: "and", rules: [rank] })).toBe(
    true,
  );
  expect(compactOutcome(PROFICIENCY_GRANTS, { combinator: "or", rules: [rank] })).toBe(
    false,
  );
  expect(
    compactOutcome(PROFICIENCY_GRANTS, {
      combinator: "and",
      rules: [rank, { ...rank, operator: "lte", value: "master" }],
    }),
  ).toBe(false);
});

it("keeps a negated progression effect distinct from proficiency and restores its target and operation", async () => {
  const scope = PROGRESSION_EFFECTS;
  const definitions = [
    fieldFixture(scope, "collection", "Progression effect"),
    ...[
      { path: "target", label: "Target", choices: ["darkvision", "low-light vision"] },
      {
        path: "operation",
        label: "Operation",
        choices: ["grant", "choose", "suppress", "replace"],
      },
    ].map(({ path, label, choices }) => ({
      ...fieldFixture(scope + "[]." + path, "string", label),
      scope,
      path,
      choices,
    })),
  ];
  const filterEditor = editorFixture([...fields, ...definitions]);
  const encoded = encodeFilterUrl({
    kind: "not",
    predicate: {
      kind: "exists",
      collection: scope,
      scope_id: "effect",
      predicate: {
        kind: "all_of",
        children: [
          { kind: "compare", field: "target", op: "eq", value: "darkvision" },
          { kind: "compare", field: "operation", op: "eq", value: "grant" },
        ],
      },
    },
  });
  const query = predicateBuilder(decodeFilterUrl(encoded), definitions);
  expect(encodeFilterUrl(builderPredicate(query, definitions)!)).toBe(encoded);
  const rule = query.rules[0];
  if ("rules" in rule) throw new Error("expected an atomic effect");
  expect(rule.meta?.atlasExcluded).toBe(true);
  expect(compactOutcome(scope, rule.value)).toBe(true);
  expect(compactOutcome(PROFICIENCY_GRANTS, rule.value)).toBe(false);
  const changed = vi.fn();
  render(
    <QueryClientProvider client={new QueryClient()}>
      <OutcomeInput
        field={filterEditor.groups[0].fields[fields.length]}
        editor={filterEditor}
        workspace={{ search: DEFAULT_SEARCH_STATE, setSearch: vi.fn(), filterEditor }}
        query={rule.value}
        excluded
        canAddFacet={false}
        onChange={changed}
      />
    </QueryClientProvider>,
  );
  expect(screen.queryByRole("combobox", { name: "Granted rank" })).toBeNull();
  fireEvent.mouseDown(screen.getByRole("combobox", { name: "Operation" }));
  fireEvent.click(
    await screen.findByText("replace", {
      selector: ".ant-select-item-option-content span",
    }),
  );
  expect(changed).toHaveBeenCalledWith(
    expect.objectContaining({
      rules: [
        expect.objectContaining({ field: scope + "[].target", value: "darkvision" }),
        expect.objectContaining({ field: scope + "[].operation", value: "replace" }),
      ],
    }),
  );
});
