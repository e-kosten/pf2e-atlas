import {
  act,
  fireEvent,
  render as rtlRender,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { ConfigProvider, Grid } from "antd";
import { useState, type ComponentProps, type ReactElement } from "react";
import { RouterTestContext } from "../../test/router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { FilterControls } from "./FilterPanel";
import { DEFAULT_SEARCH_STATE, type SearchFormState } from "./searchState";
import { editorFixture, fieldFixture, valuesFixture } from "../../test/fixtures";
import type {
  FilterActorMetric,
  FilterDiscoveryContext,
  FilterEditorView,
  QueryPredicate,
} from "../../generated/atlas";
import * as atlasApi from "../../api/atlasApi";
function render(ui: ReactElement) {
  return rtlRender(ui, { wrapper: RouterTestContext });
}

const kindLabels = { kind: { creature: "Creature", spell: "Spell" } };
const actorMetricCatalog = () => {
  const editor = editorFixture([
    fieldFixture("abilities.str.modifier", "number", "Strength Modifier"),
    fieldFixture("abilities.dex.modifier", "number", "Dexterity Modifier"),
    fieldFixture("skills.athletics.modifier", "number", "Athletics Modifier"),
    fieldFixture("skills.athletics.rank", "number", "Athletics Rank"),
    fieldFixture("skills.arcana.modifier", "number", "Arcana Modifier"),
    fieldFixture("skills.arcana.rank", "number", "Arcana Rank"),
  ]);
  const metrics: FilterActorMetric[] = [
    { kind: "ability", entity: "str", entity_label: "Strength", measure: "modifier" },
    { kind: "ability", entity: "dex", entity_label: "Dexterity", measure: "modifier" },
    {
      kind: "skill",
      entity: "athletics",
      entity_label: "Athletics",
      measure: "modifier",
    },
    { kind: "skill", entity: "athletics", entity_label: "Athletics", measure: "rank" },
    { kind: "skill", entity: "arcana", entity_label: "Arcana", measure: "modifier" },
    { kind: "skill", entity: "arcana", entity_label: "Arcana", measure: "rank" },
  ];
  editor.groups[0].fields.forEach((field, index) => {
    field.actor_metric = metrics[index];
  });
  return editor;
};
function chooseActorMetricOption(label: string, option: string) {
  const control = screen.getByRole("combobox", { name: label });
  fireEvent.mouseDown(control);
  fireEvent.click(screen.getAllByText(option, { exact: true }).slice(-1)[0]);
}

describe("combined ability and skill conditions", () => {
  beforeEach(() => vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true }));
  afterEach(() => vi.restoreAllMocks());

  it("offers two families, waits for a complete selection, and retains numeric criteria when changing entity", async () => {
    const change = renderControls(actorMetricCatalog());
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Add condition" }));
    expect(screen.getByRole("option", { name: "Ability" })).toBeInTheDocument();
    expect(screen.getByRole("option", { name: "Skill" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Strength Modifier" })).toBeNull();
    expect(screen.queryByRole("option", { name: "Athletics Rank" })).toBeNull();
    fireEvent.click(screen.getAllByText("Ability", { exact: true }).slice(-1)[0]);
    expect(change).not.toHaveBeenCalled();
    chooseActorMetricOption("Ability", "Strength");
    expect(change).not.toHaveBeenCalled();
    fireEvent.change(screen.getByRole("textbox", { name: "Strength Modifier" }), {
      target: { value: "3" },
    });
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({
            kind: "compare",
            field: "abilities.str.modifier",
            value: 3,
          }),
        }),
      ),
    );
    chooseActorMetricOption("Ability", "Dexterity");
    expect(screen.getByRole("textbox", { name: "Dexterity Modifier" })).toHaveValue(
      "3",
    );
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({
            field: "abilities.dex.modifier",
            value: 3,
          }),
        }),
      ),
    );
  });

  it("uses a skill/statistic picker and named ranks without sending a UI family field to the query", async () => {
    const change = renderControls(actorMetricCatalog());
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    chooseActorMetricOption("Add condition", "Skill");
    chooseActorMetricOption("Skill", "Athletics");
    fireEvent.change(screen.getByRole("textbox", { name: "Athletics Modifier" }), {
      target: { value: "20" },
    });
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({
            field: "skills.athletics.modifier",
            value: 20,
          }),
        }),
      ),
    );
    change.mockClear();
    chooseActorMetricOption("Skill statistic", "Proficiency rank");
    expect(change).toHaveBeenLastCalledWith(expect.objectContaining({ filter: null }));
    chooseActorMetricOption("Athletics Rank", "Expert");
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({ field: "skills.athletics.rank", value: 2 }),
        }),
      ),
    );
    chooseActorMetricOption("Skill", "Arcana");
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({ field: "skills.arcana.rank", value: 2 }),
        }),
      ),
    );
    expect(
      screen.getByRole("combobox", { name: "Arcana Rank" }).closest(".ant-select"),
    ).toHaveTextContent("Expert");
  });

  it("uses opaque field identifiers and explicit entity labels from discovery", async () => {
    const editor = actorMetricCatalog();
    const rank = editor.groups[0].fields[3];
    rank.definition.id = "opaque";
    rank.definition.path = "statistic.value";
    rank.label = "Trained status";
    const change = renderControls(editor);
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    chooseActorMetricOption("Add condition", "Skill");
    chooseActorMetricOption("Skill", "Athletics");
    chooseActorMetricOption("Skill statistic", "Proficiency rank");
    chooseActorMetricOption("Trained status", "Expert");
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({ field: "statistic.value", value: 2 }),
        }),
      ),
    );
  });

  it("keeps the selected Skill family available when the remaining filter excludes actor metrics", async () => {
    const editor = actorMetricCatalog();
    editor.groups.push(
      ...editorFixture([fieldFixture("level", "number", "Level")]).groups.map(
        (group) => ({ ...group, id: "levels", label: "Levels" }),
      ),
    );
    const discovery = vi
      .spyOn(atlasApi, "discoverFilterApplicability")
      .mockResolvedValue({
        artifact_generation: editor.artifact_generation,
        excluded_field_ids: editor.groups[0].fields.map((field) => field.definition.id),
      });
    const change = renderControls(
      editor,
      {
        kind: "all_of",
        children: [
          { kind: "compare", field: "skills.athletics.rank", op: "gte", value: 2 },
          { kind: "compare", field: "level", op: "eq", value: 2 },
        ],
      },
      null,
      {},
      { kind: "filtered", filter: null },
    );
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.mouseDown(screen.getAllByRole("combobox", { name: "Filter field" })[0]);
    const menu = within(
      document.querySelector<HTMLElement>(
        ".ant-select-dropdown:not(.ant-select-dropdown-hidden)",
      )!,
    );
    expect(await menu.findByText("Skill")).toBeInTheDocument();
    expect(menu.queryByText("Ability")).toBeNull();
    expect(menu.getByText("Level")).toBeInTheDocument();
    expect(discovery).toHaveBeenCalledTimes(1);
    expect(change).not.toHaveBeenCalled();
  });

  it("restores an existing rank condition, including an unrecognized authored numeric rank", async () => {
    const change = renderControls(actorMetricCatalog(), {
      kind: "compare",
      field: "skills.arcana.rank",
      op: "gte",
      value: 5,
      clause_id: "retained-rank",
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    expect(
      screen.getByRole("combobox", { name: "Skill" }).closest(".ant-select"),
    ).toHaveTextContent("Arcana");
    expect(
      screen.getByRole("combobox", { name: "Skill statistic" }).closest(".ant-select"),
    ).toHaveTextContent("Proficiency rank");
    expect(
      screen.getByRole("combobox", { name: "Arcana Rank" }).closest(".ant-select"),
    ).toHaveTextContent("Rank 5");
    expect(change).not.toHaveBeenCalled();
    chooseActorMetricOption("Arcana Rank", "Master");
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({
            field: "skills.arcana.rank",
            op: "gte",
            value: 3,
            clause_id: "retained-rank",
          }),
        }),
      ),
    );
  });

  it("keeps named rank ranges incomplete until both bounds exist", async () => {
    const change = renderControls(actorMetricCatalog(), {
      kind: "compare",
      field: "skills.athletics.rank",
      op: "gte",
      value: 2,
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    chooseActorMetricOption("Condition for Athletics Rank", "between");
    expect(screen.queryByText("Enter a numeric value")).toBeNull();
    expect(screen.queryByText("Enter minimum and maximum")).toBeNull();
    chooseActorMetricOption("Athletics Rank minimum", "Expert");
    expect(change).not.toHaveBeenCalled();
    chooseActorMetricOption("Athletics Rank maximum", "Legendary");
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({
            kind: "all_of",
            children: [
              expect.objectContaining({
                kind: "compare",
                field: "skills.athletics.rank",
                op: "gte",
                value: 2,
              }),
              expect.objectContaining({
                kind: "compare",
                field: "skills.athletics.rank",
                op: "lte",
                value: 4,
              }),
            ],
          }),
        }),
      ),
    );
  });

  it("retains an existing skill-rank availability condition alongside the family pickers", async () => {
    const change = renderControls(actorMetricCatalog(), {
      kind: "state_match",
      field: "skills.athletics.rank",
      state: "null",
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    chooseActorMetricOption("Athletics Rank availability", "Missing from source");
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({
            kind: "state_match",
            field: "skills.athletics.rank",
            state: "missing",
          }),
        }),
      ),
    );
  });
});

function renderControls(
  editor: FilterEditorView,
  predicate: QueryPredicate | null = null,
  filterError: string | null = null,
  presentation: Pick<
    ComponentProps<typeof FilterControls>,
    "layout" | "includeSearch" | "scopedToolbar"
  > = {},
  discoveryContext?: FilterDiscoveryContext,
) {
  const onChange = vi.fn();
  function Harness() {
    const [search, setSearch] = useState<SearchFormState>({
      ...DEFAULT_SEARCH_STATE,
      filter: predicate,
      filterError,
    });
    return (
      <FilterControls
        includeSearch={false}
        {...presentation}
        filterState={{
          search,
          setSearch: (next) => {
            setSearch(next);
            onChange(next);
          },
          filterEditor: editor,
          filterApplicabilityCurrent: true,
          filterDiscoveryContext: discoveryContext && {
            ...discoveryContext,
            filter: search.filter,
          },
        }}
      />
    );
  }
  render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <Harness />
      </QueryClientProvider>
    </ConfigProvider>,
  );
  return onChange;
}
describe("main Search scoped quick filters", () => {
  beforeEach(() => vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true }));
  afterEach(() => vi.restoreAllMocks());

  const kind: QueryPredicate = {
    kind: "in",
    field: "kind",
    values: ["spell", "general_feat"],
  };
  const rank: QueryPredicate = {
    kind: "compare",
    field: "spell.rank",
    op: "eq",
    value: 2,
  };
  const selection: QueryPredicate = { kind: "all_of", children: [kind, rank] };
  const options = { scopedToolbar: true, layout: "toolbar" } as const;

  function scopedEditor() {
    return {
      ...editorFixture([
        {
          ...fieldFixture("kind", "string", "Kind"),
          choices: ["spell", "general_feat"],
        },
        fieldFixture("level_or_rank", "number", "Level / Rank"),
        fieldFixture("spell.rank", "number", "Spell Rank"),
      ]),
      search_toolbar: {
        kind_scope: kind,
        has_refinements: true,
        fields: [
          { field_id: "kind", label: "Kind" },
          { field_id: "level_or_rank", label: "Level / Rank" },
        ],
        retained_fields: [{ field_id: "spell.rank", label: "Rank" }],
      },
    };
  }

  it("keeps the original Rank criterion removable when the numeric slot becomes Level / Rank", () => {
    const change = renderControls(scopedEditor(), selection, null, options);
    expect(
      screen.getByRole("button", { name: /edit level \/ rank range/i }),
    ).toBeInTheDocument();
    const retained = screen.getByRole("button", { name: "Remove Rank filter" });
    expect(retained).toHaveTextContent("Rank: 2");
    fireEvent.click(retained);
    expect(change).toHaveBeenCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({
          kind: "all_of",
          children: [expect.objectContaining(kind)],
        }),
      }),
    );
  });

  it("clears refinements while preserving the selected Kind", () => {
    const change = renderControls(scopedEditor(), selection, null, options);
    fireEvent.click(screen.getByRole("button", { name: "Clear refinements" }));
    expect(change).toHaveBeenCalledWith(expect.objectContaining({ filter: kind }));
  });

  it("clears Kind when no other filters remain", () => {
    const editor = scopedEditor();
    editor.search_toolbar.has_refinements = false;
    editor.search_toolbar.retained_fields = [];
    const change = renderControls(editor, kind, null, options);
    fireEvent.click(screen.getByRole("button", { name: "Clear Kind" }));
    expect(change).toHaveBeenCalledWith(expect.objectContaining({ filter: null }));
  });

  it("clears an unfinished group before clearing the selected Kind", () => {
    const editor = scopedEditor();
    editor.search_toolbar.has_refinements = false;
    editor.search_toolbar.retained_fields = [];
    const change = renderControls(editor, kind, null, options);
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.click(screen.getByRole("button", { name: "Add group" }));
    expect(change).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    fireEvent.click(screen.getByRole("button", { name: "Clear refinements" }));
    expect(change).toHaveBeenLastCalledWith(expect.objectContaining({ filter: kind }));
    fireEvent.click(screen.getByRole("button", { name: "Clear Kind" }));
    expect(change).toHaveBeenLastCalledWith(expect.objectContaining({ filter: null }));
  });

  it("keeps an applied movement condition under Advanced", () => {
    const editor = scopedEditor();
    editor.search_toolbar.retained_fields = [];
    const filter: QueryPredicate = {
      kind: "exists",
      collection: "movement.speeds",
      scope_id: "movement-scope",
      predicate: { kind: "compare", field: "type", op: "eq", value: "fly" },
    };
    renderControls(editor, filter, null, options);
    expect(
      screen.queryByRole("button", { name: /edit movement/i }),
    ).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Advanced filters" })).toHaveAttribute(
      "aria-description",
      "Additional filters applied",
    );
  });
});

describe("shared common and maintained advanced filters", () => {
  beforeEach(() => vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true }));
  afterEach(() => vi.restoreAllMocks());
  it("marks Advanced when applied conditions have no chip, without adding an expression to the selections row", () => {
    const change = renderControls(
      editorFixture([fieldFixture("level", "number", "Level")]),
      { kind: "compare", field: "level", op: "gt", value: 5 },
      null,
      { layout: "toolbar" },
    );
    const advanced = screen.getByRole("button", { name: "Advanced filters" });
    expect(advanced).toHaveAttribute("aria-description", "Additional filters applied");
    expect(screen.queryByText("Grouped filters")).toBeNull();
    expect(screen.queryByText("Additional filters applied")).toBeNull();
    fireEvent.click(advanced);
    expect(screen.getByRole("dialog", { name: "Advanced filters" })).toBeVisible();
    expect(change).not.toHaveBeenCalled();
  });

  it("removes an applied numeric range and returns keyboard focus to its stable trigger", async () => {
    const change = renderControls(
      editorFixture([fieldFixture("level_or_rank", "number", "Level / rank")]),
      { kind: "compare", field: "level_or_rank", op: "gte", value: 5 },
      null,
      { layout: "toolbar" },
    );
    const clear = screen.getByRole("button", { name: "Clear Level / rank range" });
    act(() => clear.focus());
    fireEvent.click(clear);
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Edit Level / rank range: Any" }),
      ).toHaveFocus(),
    );
    expect(
      screen.queryByRole("button", { name: "Clear Level / rank range" }),
    ).toBeNull();
    expect(change).toHaveBeenLastCalledWith(expect.objectContaining({ filter: null }));
  });

  it("distinguishes open bounds, exact values and ranges while editing and clearing", async () => {
    const change = renderControls(
      editorFixture([fieldFixture("level_or_rank", "number", "Level / rank")]),
      null,
      null,
      { layout: "toolbar" },
    );
    const trigger = screen.getByRole("button", {
      name: "Edit Level / rank range: Any",
    });
    expect(trigger).toHaveTextContent("Level / rank");
    expect(trigger).not.toHaveAttribute("aria-description");
    expect(
      screen.queryByRole("button", { name: "Clear Level / rank range" }),
    ).toBeNull();
    fireEvent.click(trigger);
    const minimum = await screen.findByRole("textbox", {
      name: "Level / rank minimum",
    });
    const maximum = screen.getByRole("textbox", {
      name: "Level / rank maximum",
    });
    await waitFor(() =>
      expect(screen.getByText("Minimum", { exact: true })).toBeVisible(),
    );
    expect(screen.getByText("Maximum", { exact: true })).toBeVisible();
    fireEvent.change(minimum, { target: { value: "9007199254740993" } });
    expect(trigger).not.toHaveAttribute("aria-description");
    expect(change).not.toHaveBeenCalled();
    fireEvent.change(minimum, { target: { value: "" } });
    fireEvent.change(maximum, { target: { value: "6" } });
    expect(trigger).toHaveAttribute("aria-description", "Filter applied");
    expect(
      screen.getByRole("button", { name: "Clear Level / rank range" }),
    ).toHaveTextContent("Level / rank: ≤ 6");
    expect(trigger).toHaveAccessibleName("Edit Level / rank range: 6 or lower");
    fireEvent.change(minimum, { target: { value: "6" } });
    expect(
      screen.getByRole("button", { name: "Clear Level / rank range" }),
    ).toHaveTextContent(/^Level \/ rank: 6$/);
    expect(trigger).toHaveAccessibleName("Edit Level / rank range: Exactly 6");
    fireEvent.change(minimum, { target: { value: "6.0" } });
    expect(
      screen.getByRole("button", { name: "Clear Level / rank range" }),
    ).toHaveTextContent(/^Level \/ rank: 6\.0$/);
    fireEvent.change(maximum, { target: { value: "" } });
    expect(
      screen.getByRole("button", { name: "Clear Level / rank range" }),
    ).toHaveTextContent("Level / rank: ≥ 6.0");
    expect(trigger).toHaveAccessibleName("Edit Level / rank range: 6.0 or higher");
    fireEvent.change(minimum, { target: { value: "0" } });
    expect(
      screen.getByRole("button", { name: "Clear Level / rank range" }),
    ).toHaveTextContent("Level / rank: ≥ 0");
    fireEvent.change(minimum, { target: { value: "-1" } });
    fireEvent.change(maximum, { target: { value: "6" } });
    expect(
      screen.getByRole("button", { name: "Clear Level / rank range" }),
    ).toHaveTextContent("Level / rank: -1–6");
    expect(trigger).toHaveAccessibleName("Edit Level / rank range: -1 to 6");
    fireEvent.click(
      within(screen.getByRole("dialog", { name: "Level / rank" })).getByRole("button", {
        name: "Clear",
      }),
    );
    expect(trigger).toHaveTextContent("Level / rank");
    expect(trigger).not.toHaveAttribute("aria-description");
    expect(
      screen.queryByRole("button", { name: "Clear Level / rank range" }),
    ).toBeNull();
    expect(minimum).toHaveValue("");
    expect(maximum).toHaveValue("");
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({ filter: null }),
      ),
    );
  });
  it("keeps the search draft, focus and fixed controls mounted while filter definitions arrive", () => {
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const setSearch = vi.fn();
    const catalog = editorFixture([
      fieldFixture("level_or_rank", "number", "Level / rank"),
    ]);
    const view = (filterEditor?: FilterEditorView, loading = false) => (
      <ConfigProvider theme={{ token: { motion: false } }}>
        <QueryClientProvider client={client}>
          <FilterControls
            layout="toolbar"
            filterState={{
              search: DEFAULT_SEARCH_STATE,
              setSearch,
              filterEditor,
              filterDiscoveryLoading: loading,
            }}
          />
        </QueryClientProvider>
      </ConfigProvider>
    );
    const { rerender } = render(view(undefined, true));
    const input = screen.getByRole("searchbox", { name: "Search records" });
    const advanced = screen.getByRole("button", { name: "Advanced filters" });
    const pending = screen.getByRole("status", { name: "Loading filters" });
    expect(input.closest(".filter-controls__search-row")).not.toContainElement(pending);
    expect(pending.closest(".filter-controls__criteria")).not.toBeNull();
    input.focus();
    fireEvent.change(input, { target: { value: "unfinished spell search" } });
    rerender(view(catalog));
    expect(screen.getByRole("searchbox", { name: "Search records" })).toBe(input);
    expect(input).toHaveValue("unfinished spell search");
    expect(input).toHaveFocus();
    expect(screen.getByRole("button", { name: "Advanced filters" })).toBe(advanced);
    expect(screen.queryByRole("status", { name: "Loading filters" })).toBeNull();
    const level = screen.getByRole("button", { name: "Edit Level / rank range: Any" });
    rerender(view(catalog, true));
    expect(screen.getByRole("button", { name: "Edit Level / rank range: Any" })).toBe(
      level,
    );
    expect(screen.queryByRole("status", { name: "Loading filters" })).toBeNull();
    expect(input).toHaveFocus();
    expect(setSearch).not.toHaveBeenCalled();
  });
  it("does not announce pending changes for an empty filter draft", () => {
    renderControls(
      editorFixture([fieldFixture("defenses.hp.maximum", "number", "Maximum HP")]),
    );
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Add condition" }));
    expect(screen.queryByText("Changes pending")).not.toBeInTheDocument();
  });
  it("composes a search row and common/advanced controls once while preserving the predicate on submit", () => {
    const field = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["creature"],
    };
    const predicate = {
      kind: "in" as const,
      field: "kind",
      values: ["creature"],
    };
    const change = renderControls(editorFixture([field]), predicate, null, {
      layout: "toolbar",
      includeSearch: true,
    });
    const input = screen.getByRole("searchbox", { name: "Search records" });
    const row = input.closest(".primary-toolbar")!;
    expect(row).toHaveClass("filter-controls__search-row");
    const toolbar = input.closest(".filter-toolbar")!;
    expect(toolbar).toContainElement(
      screen.getByRole("button", { name: "Edit Kind filter" }),
    );
    expect(toolbar).toContainElement(
      screen.getByRole("button", { name: "Advanced filters" }),
    );
    expect(screen.getAllByRole("searchbox", { name: "Search records" })).toHaveLength(
      1,
    );
    fireEvent.change(input, { target: { value: "masked spirit" } });
    expect(change).not.toHaveBeenCalled();
    fireEvent.keyDown(input, { key: "Enter", keyCode: 13, code: "Enter" });
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({ query: "masked spirit", filter: predicate }),
    );
  });

  it("keeps individual exclusion reversible after successful edits", () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["familiar"],
    };
    const change = renderControls(editorFixture([kind], kindLabels), {
      kind: "not",
      predicate: { kind: "in", field: kind.path, values: ["familiar"] },
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    const operator = screen.getByRole("combobox", { name: "Condition for Kind" });
    fireEvent.mouseDown(operator);
    fireEvent.click(screen.getAllByText("in", { exact: true }).slice(-1)[0]);
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({ filter: expect.objectContaining({ kind: "in" }) }),
    );
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Condition for Kind" }));
    fireEvent.click(screen.getAllByText("is none of", { exact: true }).slice(-1)[0]);
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({ filter: expect.objectContaining({ kind: "not" }) }),
    );
  });
  it("converts a selected singleton when changing In to Is not", () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["familiar"],
    };
    const change = renderControls(editorFixture([kind], kindLabels), {
      kind: "in",
      field: kind.path,
      values: ["familiar"],
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Condition for Kind" }));
    fireEvent.click(screen.getAllByText("neq", { exact: true }).slice(-1)[0]);
    expect(screen.queryByText("Enter a value")).toBeNull();
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({ op: "neq", value: "familiar" }),
      }),
    );
  });
  it("renders restored boolean choices and commits their typed values", () => {
    const field = fieldFixture("actor.has_reactions", "boolean", "Has reactions");
    const editor = editorFixture([field]);
    editor.groups[0].fields[0].choices = [
      { value: true, label: "Yes" },
      { value: false, label: "No" },
    ];
    const change = renderControls(editor, {
      kind: "compare",
      field: field.path,
      op: "eq",
      value: false,
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    const value = screen.getByRole("combobox", { name: "Has reactions" });
    expect(value.parentElement).toHaveTextContent("No");
    fireEvent.mouseDown(value);
    fireEvent.click(screen.getAllByText("Yes", { exact: true }).slice(-1)[0]);
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({ kind: "compare", value: true }),
      }),
    );
  });
  it("keeps a newly added empty group available for its first condition", () => {
    renderControls(
      editorFixture([fieldFixture("defenses.hp.maximum", "number", "Maximum HP")]),
      {
        kind: "compare",
        field: "defenses.hp.maximum",
        op: "gte",
        value: 80,
      },
    );
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.click(screen.getByRole("button", { name: "Add group" }));
    const choosers = screen.getAllByRole("combobox", { name: "Add condition" });
    expect(choosers).toHaveLength(2);
    fireEvent.mouseDown(choosers[1]);
    fireEvent.click(screen.getAllByText("Maximum HP", { exact: true }).slice(-1)[0]);
    expect(screen.getAllByRole("combobox", { name: "Filter field" })).toHaveLength(2);
  });
  it("shares unfinished common numeric input with Advanced and corrects it there", () => {
    const level = fieldFixture("level_or_rank", "number", "Level / rank");
    const change = renderControls(editorFixture([level]), {
      kind: "compare",
      field: level.path,
      op: "gte",
      value: 1,
    });
    fireEvent.change(screen.getByRole("textbox", { name: "Level / rank minimum" }), {
      target: { value: "-" },
    });
    expect(change).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    const advanced = screen.getByRole("dialog", { name: "Advanced filters" });
    const bound = within(advanced).getByRole("textbox", {
      name: "Level / rank minimum",
    });
    expect(bound).toHaveValue("-");
    fireEvent.change(bound, {
      target: { value: "2" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(screen.getByRole("textbox", { name: "Level / rank minimum" })).toHaveValue(
      "2",
    );
    expect(change).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({
        filter: expect.objectContaining({
          kind: "compare",
          field: "level_or_rank",
          op: "gte",
          value: 2,
        }),
        filterError: null,
      }),
    );
  });
  it("shows the current Kind draft while an unrelated numeric condition is unfinished", async () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["creature", "spell"],
    };
    const hp = fieldFixture("defenses.hp.maximum", "number", "Maximum HP");
    const change = renderControls(editorFixture([kind, hp], kindLabels), {
      kind: "all_of",
      children: [
        { kind: "compare", field: kind.path, op: "eq", value: "creature" },
        { kind: "compare", field: hp.path, op: "gte", value: 80 },
      ],
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Maximum HP" }), {
      target: { value: "-" },
    });
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Kind" }));
    fireEvent.click(screen.getAllByText("Spell", { exact: true }).slice(-1)[0]);
    expect(change).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    fireEvent.click(screen.getByRole("button", { name: "Edit Kind filter" }));
    await waitFor(() =>
      expect(
        screen.getByRole("button", {
          name: "Kind: Spell, included; activate to exclude",
        }),
      ).toBeVisible(),
    );
  });
  it("explains a malformed URL with the drawer closed and lets Clear recover", () => {
    const onChange = renderControls(
      editorFixture([fieldFixture("kind")]),
      null,
      "Invalid structured filter URL",
    );
    expect(screen.getByText("Invalid structured filter URL")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Clear filters" }));
    expect(screen.queryByText("Invalid structured filter URL")).toBeNull();
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ filter: null, filterError: null }),
    );
  });
  it("uses ordered backend common labels and keeps invalid ranges local", async () => {
    const editor = editorFixture([
      fieldFixture("level_or_rank", "number", "Level / rank"),
      fieldFixture("rarity"),
    ]);
    const onChange = renderControls(editor, {
      kind: "compare",
      clause_id: "level",
      field: "level_or_rank",
      op: "gte",
      value: 1,
    });
    const input = screen.getByRole("textbox", { name: "Level / rank minimum" });
    fireEvent.change(input, { target: { value: "9007199254740993" } });
    expect(await screen.findByText(/exact numeric range/)).toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
    fireEvent.change(input, { target: { value: "2" } });
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filterError: null,
        filter: expect.objectContaining({ clause_id: "level", value: 2 }),
      }),
    );
    fireEvent.change(input, { target: { value: "-" } });
    expect(await screen.findByText("Enter a finite numeric value")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Clear filters" }));
    expect(screen.getByRole("textbox", { name: "Level / rank minimum" })).toHaveValue(
      "",
    );
    expect(screen.queryByText("Enter a finite numeric value")).toBeNull();
    expect(screen.queryByRole("button", { name: "Clear filters" })).toBeNull();
    expect(screen.getByRole("button", { name: "Advanced filters" })).toHaveFocus();
    expect(onChange).toHaveBeenLastCalledWith(
      expect.objectContaining({ filter: null, filterError: null }),
    );
  });
  it("retains invalid range input while the catalog reloads and adopts new definitions", async () => {
    const onChange = vi.fn();
    const editor = editorFixture([
      fieldFixture("level_or_rank", "number", "Level / rank"),
    ]);
    function Harness({ catalog }: { catalog?: FilterEditorView }) {
      const [search, setSearch] = useState<SearchFormState>({
        ...DEFAULT_SEARCH_STATE,
        filter: { kind: "compare", field: "level_or_rank", op: "gte", value: 1 },
      });
      return (
        <FilterControls
          includeSearch={false}
          filterState={{
            search,
            setSearch: (next) => {
              setSearch(next);
              onChange(next);
            },
            filterEditor: catalog,
            filterDiscoveryLoading: !catalog,
          }}
        />
      );
    }
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const view = (catalog?: FilterEditorView) => (
      <ConfigProvider theme={{ token: { motion: false } }}>
        <QueryClientProvider client={client}>
          <Harness catalog={catalog} />
        </QueryClientProvider>
      </ConfigProvider>
    );
    const { rerender } = render(view(editor));
    fireEvent.change(screen.getByRole("textbox", { name: "Level / rank minimum" }), {
      target: { value: "9007199254740993" },
    });
    expect(await screen.findByText(/exact numeric range/)).toBeVisible();
    rerender(view());
    expect(screen.queryByRole("textbox", { name: "Level / rank minimum" })).toBeNull();
    const updated = editorFixture([
      fieldFixture("level_or_rank", "number", "Updated level"),
    ]);
    rerender(view(updated));
    expect(screen.getByRole("textbox", { name: "Updated level minimum" })).toHaveValue(
      "9007199254740993",
    );
    expect(screen.getByText(/exact numeric range/)).toBeVisible();
    expect(screen.queryByText("Level / rank")).toBeNull();
    expect(onChange).not.toHaveBeenCalled();
  });
  it("retains a complex expression and offers the advanced editor instead of flattening it", () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["creature", "spell"],
    };
    const predicate: QueryPredicate = {
      kind: "any_of",
      clause_id: "root",
      children: [
        { kind: "in", clause_id: "kind", field: kind.path, values: ["creature"] },
      ],
    };
    const change = renderControls(editorFixture([kind]), predicate);
    fireEvent.click(
      screen.getByRole("button", { name: "Edit Kind in advanced filters" }),
    );
    expect(
      screen.getByRole("combobox", { name: "Match conditions" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Filter field" })).toBeInTheDocument();
    expect(change).not.toHaveBeenCalled();
  });
  it("keeps negative filters editable without unavailable-count notices", () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["creature"],
    };
    renderControls(editorFixture([kind], kindLabels), {
      kind: "not",
      predicate: {
        kind: "in",
        clause_id: "kind",
        field: kind.path,
        values: ["creature"],
      },
    });
    expect(
      screen.queryByText("Counts unavailable for this condition"),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Edit Kind filter" }));
    expect(
      screen.getByRole("button", {
        name: "Kind: Creature, excluded; activate to clear",
      }),
    ).toBeEnabled();
  });
  it("keeps unsafe advanced numeric drafts visible without changing committed criteria", async () => {
    const change = renderControls(
      editorFixture([fieldFixture("level", "number", "Creature level")]),
      {
        kind: "compare",
        clause_id: "level",
        field: "level",
        op: "gte",
        value: 1,
      },
    );
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Creature level minimum" }), {
      target: { value: "-" },
    });
    expect(await screen.findByText("Enter a finite numeric value")).toBeInTheDocument();
    expect(change).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: "Creature level minimum" })).toHaveValue(
      "-",
    );
  });
  it("retains match-all trait semantics in the advanced editor without offering a simplified picker", () => {
    const traits = fieldFixture("traits", "set", "Traits");
    const predicate: QueryPredicate = {
      kind: "set_match",
      clause_id: "all-traits",
      field: "traits",
      op: "includes_all",
      values: ["fire", "magical"],
    };
    const change = renderControls(editorFixture([traits]), predicate);
    expect(
      screen.queryByRole("button", { name: "Edit Traits filter" }),
    ).not.toBeInTheDocument();
    fireEvent.click(
      screen.getByRole("button", { name: "Edit Traits in advanced filters" }),
    );
    expect(
      screen.getByRole("combobox", { name: "Condition for Traits" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("combobox", { name: "Condition for Traits" }).parentElement,
    ).toHaveTextContent("includes_all");
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Condition for Traits" }));
    expect(screen.getByRole("option", { name: "includes none" })).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "doesn’t include all" })).toBeNull();
    expect(change).not.toHaveBeenCalled();
  });
  it("uses a narrow Ant Drawer and returns focus after closing", async () => {
    vi.mocked(Grid.useBreakpoint).mockReturnValue({ xs: true });
    renderControls(editorFixture());
    const trigger = screen.getByRole("button", { name: "Advanced filters" });
    trigger.focus();
    fireEvent.click(trigger);
    expect(
      await screen.findByRole("dialog", { name: "Advanced filters" }),
    ).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    await waitFor(() => expect(trigger).toHaveFocus());
  });
  it("applies related filters as one condition and discards a cancelled edit", async () => {
    const change = renderControls(
      editorFixture([
        fieldFixture("armor.ac_bonus", "number", "Armor bonus"),
        fieldFixture("senses", "collection", "Senses"),
        fieldFixture("feat.casting_prerequisites", "collection", "Casting requirement"),
      ]),
    );
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    chooseActorMetricOption("Add condition", "Related entries");
    fireEvent.click(screen.getByRole("button", { name: "Configure related entries" }));
    const dialog = within(
      await screen.findByRole("dialog", { name: "Related entries" }),
    );
    chooseActorMetricOption("Relationship", "Links to");
    const apply = dialog.getByRole("button", { name: "Apply" });
    expect(apply).toBeDisabled();
    fireEvent.mouseDown(dialog.getByRole("combobox", { name: "Add condition" }));
    fireEvent.click(screen.getAllByText("Armor bonus", { exact: true }).slice(-1)[0]);
    fireEvent.change(dialog.getByRole("textbox", { name: "Armor bonus" }), {
      target: { value: "3" },
    });
    expect(apply).toBeEnabled();
    for (const condition of ["Senses", "Casting requirement"]) {
      fireEvent.mouseDown(dialog.getByRole("combobox", { name: "Add condition" }));
      fireEvent.click(screen.getAllByText(condition, { exact: true }).slice(-1)[0]);
      expect(apply).toBeDisabled();
      fireEvent.click(
        dialog.getAllByRole("button", { name: "Remove condition" }).slice(-1)[0],
      );
      expect(apply).toBeEnabled();
    }
    expect(change).not.toHaveBeenCalled();
    fireEvent.click(apply);
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({
            kind: "related_match",
            direction: "incoming",
            include_contents: true,
            predicate: expect.objectContaining({
              kind: "all_of",
              children: [
                expect.objectContaining({
                  kind: "compare",
                  field: "armor.ac_bonus",
                  value: 3,
                }),
              ],
            }),
          }),
        }),
      ),
    );
    const launcher = screen.getByRole("button", { name: "Edit related entries" });
    await waitFor(() => expect(launcher).toHaveFocus());
    change.mockClear();
    fireEvent.click(launcher);
    chooseActorMetricOption("Relationship", "Linked from");
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(launcher).toHaveFocus());
    expect(change).not.toHaveBeenCalled();
    expect(screen.getByText(/Links to · Armor bonus/)).toBeInTheDocument();
  });

  it("applies an empty Contains group as presence and offers applicable spell fields", async () => {
    const scope = "embedded.spells";
    const change = renderControls(
      editorFixture([
        fieldFixture(scope, "collection", "Spells"),
        {
          ...fieldFixture("embedded.spells[].kind", "string", "Kind"),
          scope,
          path: "kind",
          choices: ["spell"],
        },
        {
          ...fieldFixture("embedded.spells[].spell.rank", "number", "Spell rank"),
          scope,
          path: "spell.rank",
        },
      ]),
    );
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    chooseActorMetricOption("Add condition", "Related entries");
    fireEvent.click(screen.getByRole("button", { name: "Configure related entries" }));
    chooseActorMetricOption("Entry type", "Spells");
    const dialog = within(screen.getByRole("dialog", { name: "Related entries" }));
    const apply = dialog.getByRole("button", { name: "Apply" });
    expect(apply).toBeEnabled();
    fireEvent.click(apply);
    await waitFor(() =>
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({
            kind: "exists",
            collection: scope,
            predicate: { kind: "boolean_constant", value: true },
          }),
        }),
      ),
    );
    fireEvent.click(screen.getByRole("button", { name: "Edit related entries" }));
    const reopened = within(
      await screen.findByRole("dialog", { name: "Related entries" }),
    );
    fireEvent.mouseDown(reopened.getByRole("combobox", { name: "Add condition" }));
    expect(screen.queryByRole("option", { name: /^Kind$/ })).toBeNull();
    fireEvent.click(screen.getAllByText("Spell rank", { exact: true }).slice(-1)[0]);
    expect(
      reopened.getByText("Find entries with a spell that matches this filter group."),
    ).toBeInTheDocument();
    expect(reopened.getByRole("button", { name: "Apply" })).toBeDisabled();
  });

  it("preserves an imported negated Contains predicate when reapplied", async () => {
    const scope = "embedded.spells";
    const change = renderControls(
      editorFixture([fieldFixture(scope, "collection", "Spells")]),
      {
        kind: "exists",
        collection: scope,
        clause_id: "embedded",
        scope_id: "spells",
        predicate: {
          kind: "not",
          predicate: { kind: "boolean_constant", value: true },
        },
      },
    );
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.click(screen.getByRole("button", { name: "Edit related entries" }));
    const dialog = within(
      await screen.findByRole("dialog", { name: "Related entries" }),
    );
    const apply = dialog.getByRole("button", { name: "Apply" });
    expect(apply).toBeEnabled();
    fireEvent.click(apply);
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Related entries" })).toBeNull(),
    );
    expect(change).not.toHaveBeenCalled();
    expect(
      screen.getByText("Contains · Spells · Matching filters"),
    ).toBeInTheDocument();
  });

  it("offers scoped fields without another collection inside an Exists condition", async () => {
    const collection = fieldFixture(
      "embedded.equipment",
      "collection",
      "Embedded items",
    );
    const child = {
      ...fieldFixture("embedded.name", "string", "Embedded item name"),
      path: "name",
      scope: "embedded.equipment",
      choices: ["Jaws"],
    };
    const nested = {
      ...fieldFixture("nested", "collection", "Nested collection"),
      scope: "embedded.equipment",
    };
    renderControls(editorFixture([collection, child, nested]), {
      kind: "exists",
      clause_id: "embedded",
      scope_id: "scope",
      collection: "embedded.equipment",
      predicate: {
        kind: "compare",
        field: "name",
        clause_id: "name",
        op: "eq",
        value: "Jaws",
      },
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.click(screen.getByRole("button", { name: "Edit related entries" }));
    const dialog = await screen.findByRole("dialog", { name: "Related entries" });
    fireEvent.mouseDown(within(dialog).getByRole("combobox", { name: "Filter field" }));
    await waitFor(() =>
      expect(
        screen.getByRole("option", { name: "Embedded item name" }),
      ).toBeInTheDocument(),
    );
    expect(
      screen.queryByRole("option", { name: "Nested collection" }),
    ).not.toBeInTheDocument();
  });
});

describe("per-value states and the complete query", () => {
  beforeEach(() => vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true }));
  afterEach(() => vi.restoreAllMocks());
  function choose(label: string, state: string) {
    const control = screen.getByRole("combobox", { name: label });
    fireEvent.mouseDown(control);
    const listbox = document.getElementById(control.getAttribute("aria-controls")!)!;
    fireEvent.click(within(listbox).getByRole("option", { name: state }));
  }
  it("finds collapsed kinds and edits whole-group selections with exceptions", async () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["all_equipment", "armor", "weapon", "familiar"],
    };
    const editor = editorFixture([kind]);
    editor.groups[0].fields[0].choices = [
      { value: "all_equipment", label: "All equipment" },
      { value: "armor", parent_kind: "all_equipment", label: "Armor" },
      { value: "weapon", parent_kind: "all_equipment", label: "Weapon" },
      { value: "familiar", label: "Familiar", search_aliases: ["companion"] },
    ];
    const change = renderControls(editor);
    fireEvent.click(screen.getByRole("button", { name: "Edit Kind filter" }));
    const search = screen.getByRole("textbox", { name: "Search kind choices" });
    const byKind = (name: RegExp) => screen.getByRole("button", { name });
    expect(screen.queryByRole("button", { name: /^Kind: Weapon,/ })).toBeNull();
    fireEvent.change(search, { target: { value: "companion" } });
    expect(byKind(/^Kind: Familiar,/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Kind: All equipment,/ })).toBeNull();
    fireEvent.change(search, { target: { value: "weap" } });
    expect(byKind(/^Kind: All equipment,/)).toBeInTheDocument();
    fireEvent.click(byKind(/^Kind: Weapon, neutral/));
    expect(byKind(/^Remove included Weapon from Kind$/)).toBeVisible();
    fireEvent.change(search, { target: { value: "" } });
    fireEvent.click(byKind(/^Expand All equipment$/));
    expect(byKind(/^Collapse All equipment$/)).toHaveAttribute("aria-expanded", "true");
    fireEvent.click(byKind(/^Kind: All equipment, neutral/));
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({ kind: "in", values: ["all_equipment"] }),
      }),
    );
    fireEvent.click(
      byKind(/^Kind: Weapon, included by All equipment; activate to exclude$/),
    );
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({
          kind: "all_of",
          children: [
            expect.objectContaining({ kind: "in", values: ["all_equipment"] }),
            expect.objectContaining({
              kind: "not",
              predicate: expect.objectContaining({ values: ["weapon"] }),
            }),
          ],
        }),
      }),
    );
    fireEvent.click(byKind(/^Collapse All equipment$/));
    expect(byKind(/^Remove excluded Weapon from Kind$/)).toBeVisible();
    fireEvent.click(byKind(/^Remove excluded Weapon from Kind$/));
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({ kind: "in", values: ["all_equipment"] }),
      }),
    );
  });

  it("retains a journal pack from another library and recognizes its parent when edited", () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["journal"],
      choice_groups: [
        { id: "journal", children: [], dynamic_child_prefix: "journal_pack/" },
      ],
    };
    const pack = "journal_pack/absent-pack";
    const change = renderControls(
      editorFixture([kind], { kind: { journal: "All journals" } }),
      {
        kind: "in",
        field: "kind",
        values: [pack],
      },
    );
    fireEvent.click(screen.getByRole("button", { name: "Edit Kind filter" }));
    fireEvent.click(screen.getByRole("button", { name: "Expand All journals" }));
    expect(
      screen.getByRole("button", { name: /^Kind: absent-pack, included/ }),
    ).toBeInTheDocument();
    fireEvent.click(
      screen.getByRole("button", { name: /^Kind: All journals, neutral/ }),
    );
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({ kind: "in", values: ["journal"] }),
      }),
    );
  });

  it("includes and excludes individual Kind values without a field-wide mode", async () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["creature", "spell"],
    };
    const change = renderControls(editorFixture([kind], kindLabels));
    expect(screen.queryByText("creature")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Edit Kind filter" }));
    fireEvent.click(
      screen.getByRole("button", {
        name: "Kind: Creature, neutral; activate to include",
      }),
    );
    const spell = screen.getByRole("button", {
      name: "Kind: Spell, neutral; activate to include",
    });
    spell.focus();
    fireEvent.click(spell);
    await waitFor(() =>
      expect(spell).toHaveAccessibleName("Kind: Spell, included; activate to exclude"),
    );
    expect(spell).toHaveFocus();
    fireEvent.click(spell);
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({
          kind: "all_of",
          children: [
            expect.objectContaining({ kind: "in", values: ["creature"] }),
            expect.objectContaining({
              kind: "not",
              predicate: expect.objectContaining({ values: ["spell"] }),
            }),
          ],
        }),
      }),
    );
    expect(screen.getByRole("button", { name: "Edit Kind filter" })).toHaveTextContent(
      "Kind",
    );
    expect(
      screen.queryByRole("combobox", { name: "Kind include or exclude" }),
    ).not.toBeInTheDocument();
    fireEvent.click(
      screen.getByRole("button", {
        name: "Kind: Creature, included; activate to exclude",
      }),
    );
    fireEvent.click(
      screen.getByRole("button", {
        name: "Kind: Creature, excluded; activate to clear",
      }),
    );
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({
          kind: "not",
          predicate: expect.objectContaining({ values: ["spell"] }),
        }),
      }),
    );
  });
  it("shows common clauses in Advanced and adds exactly one additional condition", async () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["creature", "spell"],
    };
    const hp = fieldFixture("defenses.hp.maximum", "number", "Maximum HP");
    const common: QueryPredicate = {
      kind: "in",
      clause_id: "kind",
      field: kind.path,
      values: ["creature"],
    };
    const change = renderControls(editorFixture([kind, hp], kindLabels), common);
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    const advanced = screen.getByRole("region", { name: "Advanced filters" });
    expect(
      within(advanced).getByRole("combobox", { name: "Filter field" }),
    ).toBeInTheDocument();
    fireEvent.mouseDown(
      within(advanced).getByRole("combobox", { name: "Add condition" }),
    );
    expect(change).not.toHaveBeenCalled();
    expect(screen.queryByText("Complete this filter")).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(
      within(advanced).getAllByRole("combobox", { name: "Filter field" }),
    ).toHaveLength(1);
    fireEvent.click(screen.getAllByText("Maximum HP", { exact: true }).slice(-1)[0]);
    fireEvent.change(screen.getByRole("textbox", { name: "Maximum HP" }), {
      target: { value: "12" },
    });
    await waitFor(() => expect(change).toHaveBeenCalled());
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({
          kind: "all_of",
          children: [
            common,
            expect.objectContaining({
              field: hp.path,
              value: 12,
            }),
          ],
        }),
      }),
    );
  });
  it("shows and edits No records as a structural condition", () => {
    const change = renderControls(editorFixture(), {
      kind: "boolean_constant",
      clause_id: "constant",
      value: false,
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    choose("Structural condition", "All records");
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: { kind: "boolean_constant", clause_id: "constant", value: true },
      }),
    );
  });
  it("shows the original Kind immediately and never introduces a hidden duplicate while adding Kind", async () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["creature", "spell"],
    };
    const original: QueryPredicate = {
      kind: "in",
      clause_id: "original-kind",
      field: kind.path,
      values: ["creature"],
    };
    const change = renderControls(editorFixture([kind], kindLabels), original);
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    const advanced = screen.getByRole("region", { name: "Advanced filters" });
    expect(
      within(advanced).getAllByRole("combobox", { name: "Filter field" }),
    ).toHaveLength(1);
    fireEvent.mouseDown(
      within(advanced).getByRole("combobox", { name: "Add condition" }),
    );
    expect(
      within(advanced).getAllByRole("combobox", { name: "Filter field" }),
    ).toHaveLength(1);
    fireEvent.click(screen.getAllByText("Kind", { exact: true }).slice(-1)[0]);
    await waitFor(() =>
      expect(within(advanced).getAllByRole("combobox", { name: "Kind" })).toHaveLength(
        2,
      ),
    );
    const value = within(advanced).getAllByRole("combobox", { name: "Kind" })[1];
    fireEvent.mouseDown(value);
    fireEvent.click(screen.getAllByText("Creature", { exact: true }).slice(-1)[0]);
    await waitFor(() => expect(change).toHaveBeenCalled());
    expect(
      within(advanced).getAllByRole("combobox", { name: "Filter field" }),
    ).toHaveLength(2);
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({
          kind: "all_of",
          children: [
            original,
            expect.objectContaining({ field: kind.path, value: "creature" }),
          ],
        }),
      }),
    );
    expect(screen.queryByText("Defined in advanced filters")).toBeNull();
    fireEvent.click(
      within(advanced).getAllByRole("button", { name: "Remove condition" })[1],
    );
    expect(
      within(advanced).getAllByRole("combobox", { name: "Filter field" }),
    ).toHaveLength(1);
    expect(
      screen.getByRole("button", { name: "Edit Kind filter" }),
    ).toBeInTheDocument();
  });
  it("updates the shared Kind row while preserving an unfinished advanced number", async () => {
    const kind = {
      ...fieldFixture("kind", "string", "Kind"),
      choices: ["creature", "spell"],
    };
    const hp = fieldFixture("defenses.hp.maximum", "number", "Maximum HP");
    const original: QueryPredicate = {
      kind: "all_of",
      children: [
        { kind: "in", clause_id: "kind", field: kind.path, values: ["creature"] },
        { kind: "compare", clause_id: "hp", field: hp.path, op: "gte", value: 80 },
      ],
    };
    const change = renderControls(editorFixture([kind, hp], kindLabels), original);
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Maximum HP" }), {
      target: { value: "-" },
    });
    expect(await screen.findByText("Enter a finite numeric value")).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Close" }));
    const trigger = screen.getByRole("button", { name: "Edit Kind filter" });
    expect(trigger).toHaveAccessibleDescription("Filter applied");
    fireEvent.click(trigger);
    fireEvent.click(
      screen.getByRole("button", {
        name: "Kind: Creature, included; activate to exclude",
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    expect(trigger).toHaveAttribute("aria-description", "Filter applied");
    expect(screen.getByRole("textbox", { name: "Maximum HP" })).toHaveValue("-");
    expect(
      screen.getByRole("button", { name: "Remove excluded Creature from Kind" }),
    ).toBeInTheDocument();
    fireEvent.change(screen.getByRole("textbox", { name: "Maximum HP" }), {
      target: { value: "90" },
    });
    expect(change).toHaveBeenLastCalledWith(
      expect.objectContaining({
        filter: expect.objectContaining({
          kind: "all_of",
          children: [
            expect.objectContaining({
              kind: "not",
              predicate: expect.objectContaining({ values: ["creature"] }),
            }),
            expect.objectContaining({ field: hp.path, value: 90 }),
          ],
        }),
      }),
    );
  });
});

describe("field applicability while editing Boolean groups", () => {
  it("refreshes Base Type choices and counts as Kind selections are removed", async () => {
    const editor = editorFixture([
      {
        ...fieldFixture("kind", "string", "Kind"),
        choices: ["Creature", "Equipment", "Spell"],
      },
      fieldFixture("rarity", "string", "Rarity"),
      fieldFixture("physical.base_type", "string", "Base Type"),
    ]);
    const rarity: QueryPredicate = {
      kind: "compare",
      field: "rarity",
      op: "eq",
      value: "uncommon",
    };
    const values = vi.spyOn(atlasApi, "discoverFilterValues").mockResolvedValue(
      valuesFixture("physical.base_type", ["chain-mail"], {
        "chain-mail": "Chain Mail",
      }),
    );
    try {
      const change = renderControls(
        editor,
        {
          kind: "all_of",
          children: [
            { kind: "in", field: "kind", values: ["Creature", "Equipment", "Spell"] },
            rarity,
          ],
        },
        null,
        {},
        { kind: "filtered", filter: null, text: null },
      );
      fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
      fireEvent.mouseDown(screen.getByRole("combobox", { name: "Add condition" }));
      fireEvent.click(screen.getAllByText("Base Type", { exact: true }).slice(-1)[0]);

      const kind = screen.getByRole("combobox", { name: "Kind" });
      const toggleKind = (label: string) => {
        fireEvent.mouseDown(kind);
        fireEvent.click(screen.getAllByText(label, { exact: true }).slice(-1)[0]);
        fireEvent.keyDown(kind, { key: "Escape", code: "Escape", keyCode: 27 });
      };
      const checkBaseTypes = async (kinds: string[]) => {
        const filter = expect.objectContaining({
          kind: "all_of",
          children: kinds.length
            ? [expect.objectContaining({ field: "kind", values: kinds }), rarity]
            : [rarity],
        });
        expect(change).toHaveBeenLastCalledWith(expect.objectContaining({ filter }));
        fireEvent.click(screen.getByRole("button", { name: "Edit Base Type values" }));
        expect(
          await screen.findByRole("button", {
            name: "Base Type: Chain Mail, activate to select",
          }),
        ).toBeEnabled();
        await waitFor(() =>
          expect(values).toHaveBeenLastCalledWith(
            expect.objectContaining({
              kind: "picker",
              field_id: "physical.base_type",
              context: expect.objectContaining({ filter }),
            }),
            expect.any(AbortSignal),
          ),
        );
        fireEvent.keyDown(
          screen.getByRole("textbox", { name: "Search base type choices" }),
          {
            key: "Escape",
          },
        );
      };
      toggleKind("Creature");
      await checkBaseTypes(["Equipment", "Spell"]);
      fireEvent.click(
        within(screen.getByRole("region", { name: "Advanced filters" })).getByRole(
          "button",
          { name: "Clear" },
        ),
      );
      await checkBaseTypes([]);
      expect(screen.queryByText("Changes pending")).not.toBeInTheDocument();
    } finally {
      values.mockRestore();
    }
  });

  it("offers replacements using the other rows, keeping the current field editable", async () => {
    const editor = editorFixture([
      { ...fieldFixture("kind", "string", "Kind"), choices: ["character_advancement"] },
      fieldFixture("hazard.hardness", "number", "Hardness"),
      fieldFixture("physical.base_type", "string", "Base Type"),
      fieldFixture("level", "number", "Level"),
    ]);
    editor.groups[0].fields[3].applicable = false;
    const discover = vi
      .spyOn(atlasApi, "discoverFilterApplicability")
      .mockResolvedValue({
        artifact_generation: editor.artifact_generation,
        excluded_field_ids: ["hazard.hardness", "physical.base_type"],
      });
    const kind: QueryPredicate = {
      kind: "in",
      field: "kind",
      values: ["character_advancement"],
    };
    try {
      const change = renderControls(
        editor,
        {
          kind: "all_of",
          children: [
            kind,
            { kind: "compare", field: "hazard.hardness", op: "eq", value: 4 },
          ],
        },
        null,
        {},
        { kind: "filtered", filter: null },
      );
      fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
      expect(discover).not.toHaveBeenCalled();
      fireEvent.mouseDown(screen.getAllByRole("combobox", { name: "Filter field" })[1]);
      await waitFor(() =>
        expect(discover).toHaveBeenCalledWith(
          expect.objectContaining({
            expression: expect.objectContaining({
              kind: "all_of",
              children: [expect.objectContaining(kind)],
            }),
            expected_artifact_generation: "generation-a",
          }),
          expect.any(AbortSignal),
        ),
      );
      const menu = within(
        document.querySelector<HTMLElement>(
          ".ant-select-dropdown:not(.ant-select-dropdown-hidden)",
        )!,
      );
      expect(await menu.findByText("Level")).toBeInTheDocument();
      expect(menu.getByText("Hardness")).toBeInTheDocument();
      expect(menu.queryByText("Base Type")).toBeNull();
      expect(change).not.toHaveBeenCalled();
      fireEvent.click(menu.getByText("Level"));
      fireEvent.change(screen.getByRole("textbox", { name: "Level minimum" }), {
        target: { value: "4" },
      });
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({
            kind: "all_of",
            children: [
              expect.objectContaining(kind),
              expect.objectContaining({ field: "level", value: 4 }),
            ],
          }),
        }),
      );
    } finally {
      discover.mockRestore();
    }
  });
  it("narrows a new AND condition but allows an existing Kind condition to be replaced", () => {
    const editor = editorFixture([
      { ...fieldFixture("kind", "string", "Kind"), choices: ["creature"] },
      fieldFixture("physical.base_type", "string", "Base Type"),
      fieldFixture("hazard.hardness", "number", "Hardness"),
    ]);
    editor.groups[0].fields[1].applicable = false;
    editor.groups[0].fields[2].applicable = false;
    const change = renderControls(editor, {
      kind: "in",
      field: "kind",
      values: ["creature"],
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Add condition" }));
    const existing = screen.getByRole("combobox", { name: "Filter field" });
    const added = screen.getByRole("combobox", { name: "Add condition" });
    expect(screen.queryByRole("option", { name: "Base Type" })).not.toBeInTheDocument();
    fireEvent.keyDown(added, { key: "Escape", code: "Escape", keyCode: 27 });
    fireEvent.mouseDown(existing);
    fireEvent.click(screen.getAllByText("Base Type", { exact: true }).slice(-1)[0]);
    expect(screen.getByRole("button", { name: "Edit Base Type values" })).toBeEnabled();
    expect(change).toHaveBeenLastCalledWith(expect.objectContaining({ filter: null }));
    expect(screen.queryByText("Changes pending")).not.toBeInTheDocument();
  });

  it("lets an empty Kind condition in At least one condition matches broaden the active filter", () => {
    const editor = editorFixture([
      {
        ...fieldFixture("kind", "string", "Kind"),
        choices: ["Creature", "Equipment"],
      },
    ]);
    const counts = vi.spyOn(atlasApi, "discoverFilterCounts");
    try {
      const change = renderControls(
        editor,
        {
          kind: "any_of",
          children: [{ kind: "in", field: "kind", values: ["Creature"] }],
        },
        null,
        {},
        { kind: "filtered", filter: null, text: null },
      );
      fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
      fireEvent.mouseDown(screen.getByRole("combobox", { name: "Add condition" }));
      fireEvent.click(screen.getAllByText("Kind", { exact: true }).slice(-1)[0]);
      const kind = screen.getAllByRole("combobox", { name: "Kind" })[1];
      fireEvent.mouseDown(kind);
      expect(counts).not.toHaveBeenCalled();
      fireEvent.click(screen.getAllByText("Equipment", { exact: true }).slice(-1)[0]);
      expect(change).toHaveBeenLastCalledWith(
        expect.objectContaining({
          filter: expect.objectContaining({
            kind: "any_of",
            children: [
              expect.objectContaining({ field: "kind", values: ["Creature"] }),
              expect.objectContaining({ field: "kind", value: "Equipment" }),
            ],
          }),
        }),
      );
    } finally {
      counts.mockRestore();
    }
  });

  it.each([
    "At least one condition matches",
    "No conditions match",
    "At least one condition doesn’t match",
  ])("keeps fields available when %s can broaden the current result", (match) => {
    const editor = editorFixture([
      { ...fieldFixture("kind", "string", "Kind"), choices: ["creature"] },
      fieldFixture("hazard.hardness", "number", "Hardness"),
    ]);
    editor.groups[0].fields[1].applicable = false;
    renderControls(editor, {
      kind: "in",
      field: "kind",
      values: ["creature"],
    });
    fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Match conditions" }));
    fireEvent.click(screen.getAllByText(match, { exact: true }).slice(-1)[0]);
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Add condition" }));
    fireEvent.click(screen.getAllByText("Hardness", { exact: true }).slice(-1)[0]);
    expect(screen.getByRole("textbox", { name: "Hardness" })).toBeEnabled();
  });
});

it.each([
  { field: "level_or_rank", label: "Level / rank", op: "lt" },
  { field: "level", label: "Level", op: "gt" },
] as const)("keeps the strict operator when editing $label", ({ field, label, op }) => {
  const change = renderControls(editorFixture([fieldFixture(field, "number", label)]), {
    kind: "compare",
    clause_id: "level",
    field,
    op,
    value: 5,
  });
  fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
  const advanced = within(screen.getByRole("dialog", { name: "Advanced filters" }));
  expect(
    advanced.getByRole("combobox", { name: "Condition for " + label }).parentElement,
  ).toHaveTextContent(op);
  const value = advanced.getByRole("textbox", { name: label });
  expect(value).toHaveValue("5");
  expect(change).not.toHaveBeenCalled();
  fireEvent.change(value, { target: { value: "2.5" } });
  expect(change).toHaveBeenLastCalledWith(
    expect.objectContaining({
      filter: {
        kind: "compare",
        clause_id: "level",
        field,
        op,
        value: 2.5,
      },
    }),
  );
});

it("shows a negated Boolean comparison as Yes or No and writes a direct comparison on edit", () => {
  const change = renderControls(
    editorFixture([fieldFixture("has_description", "boolean", "Has a description")]),
    {
      kind: "not",
      predicate: {
        kind: "compare",
        clause_id: "description",
        field: "has_description",
        op: "eq",
        value: true,
      },
    },
  );
  fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
  const advanced = within(screen.getByRole("dialog", { name: "Advanced filters" }));
  const choice = advanced.getByRole("combobox", { name: "Has a description" });
  expect(choice.parentElement).toHaveTextContent("No");
  expect(
    advanced.queryByRole("combobox", { name: "Condition for Has a description" }),
  ).toBeNull();
  expect(change).not.toHaveBeenCalled();
  fireEvent.mouseDown(choice);
  fireEvent.click(screen.getAllByText("Yes", { exact: true }).slice(-1)[0]);
  expect(change).toHaveBeenLastCalledWith(
    expect.objectContaining({
      filter: {
        kind: "compare",
        clause_id: "description",
        field: "has_description",
        op: "eq",
        value: true,
      },
    }),
  );
});

it("validates a level range after leaving both bounds, without committing an inverted draft", () => {
  const level = fieldFixture("level_or_rank", "number", "Level / rank");
  const change = renderControls(editorFixture([level]), {
    kind: "compare",
    field: level.path,
    op: "gte",
    value: 4,
  });
  const min = screen.getByRole("textbox", { name: "Level / rank minimum" });
  const max = screen.getByRole("textbox", { name: "Level / rank maximum" });
  fireEvent.focus(max);
  fireEvent.change(max, { target: { value: "1" } });
  expect(screen.getByText("Minimum exceeds maximum")).toHaveAttribute(
    "aria-hidden",
    "true",
  );
  expect(change).not.toHaveBeenCalled();
  fireEvent.blur(max, { relatedTarget: min });
  expect(screen.getByText("Minimum exceeds maximum")).toHaveAttribute(
    "aria-hidden",
    "true",
  );
  fireEvent.blur(min, { relatedTarget: document.body });
  expect(screen.getByText("Minimum exceeds maximum")).toBeVisible();
  fireEvent.focus(max);
  fireEvent.change(max, { target: { value: "10" } });
  expect(screen.queryByText("Minimum exceeds maximum")).toBeNull();
  expect(change).toHaveBeenLastCalledWith(
    expect.objectContaining({
      filter: expect.objectContaining({ kind: "all_of" }),
    }),
  );
});

it("distinguishes a failed name lookup from an unavailable Links target", async () => {
  const relationship = {
    direction: "incoming" as const,
    include_contents: false,
    selection: {
      record_key: "journals:classes",
      embedded_path: [{ collection: "/pages", identity: { Stable: "psychic" } }],
      field: null,
      passage: null,
      source_fingerprint: null,
    },
  };
  const filter = {
    kind: "relationship" as const,
    clause_id: "link-test",
    relationship,
  };
  const editor = editorFixture([]);
  const props = {
    search: { ...DEFAULT_SEARCH_STATE, filter },
    setSearch: vi.fn(),
    filterEditor: editor,
    filterDiscoveryError: "Connection failed",
    refreshFilterInformation: vi.fn(),
  };
  const client = new QueryClient();
  const ui = (clauses: FilterEditorView["relationship_clauses"]) => (
    <ConfigProvider theme={{ token: { motion: false } }}>
      <QueryClientProvider client={client}>
        <FilterControls
          includeSearch={false}
          filterState={{
            ...props,
            filterEditor: { ...editor, relationship_clauses: clauses },
          }}
        />
      </QueryClientProvider>
    </ConfigProvider>
  );
  const view = render(ui([]));
  expect(screen.getByRole("button", { name: "Links" })).toHaveAccessibleDescription(
    "Filter applied",
  );
  expect(
    screen.getByRole("button", { name: /Links to Couldn’t load record name/ }),
  ).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
  expect(
    await screen.findByText(/Links to Couldn’t load record name · Main entry only/),
  ).toBeVisible();
  view.rerender(
    ui([
      {
        status: "unavailable",
        clause_id: "link-test",
        relationship,
        message: "Entry unavailable",
      },
    ]),
  );
  expect(
    await screen.findByText(/Links to Record unavailable · Main entry only/),
  ).toBeVisible();
});

it("offers normalized spell duration and Sustained while retaining an authored duration condition", () => {
  const breakpoint = vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true });
  const editor = editorFixture([
    fieldFixture("spell.duration_text", "string", "Authored duration"),
    fieldFixture("spell.duration.minutes", "number", "Duration"),
    fieldFixture("spell.sustained", "boolean", "Sustained"),
  ]);
  editor.groups[0].fields[0].existing_only = true;
  renderControls(editor, {
    kind: "compare",
    field: "spell.duration_text",
    op: "eq",
    value: "1 hour",
  });
  fireEvent.click(screen.getByRole("button", { name: "Advanced filters" }));
  expect(screen.getByText("1 hour")).toBeInTheDocument();
  fireEvent.mouseDown(screen.getByRole("combobox", { name: "Add condition" }));
  expect(screen.getByRole("option", { name: "Duration" })).toBeInTheDocument();
  expect(screen.getByRole("option", { name: "Sustained" })).toBeInTheDocument();
  expect(screen.queryByRole("option", { name: "Authored duration" })).toBeNull();
  breakpoint.mockRestore();
});
