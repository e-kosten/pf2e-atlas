import { renderWithAtlas as render } from "../../test/render";
import { ReferencePreviews } from "../../app/ReferencePreviews";
import type { MatchDisplay } from "../search/searchPreferences";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  act,
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { ConfigProvider, Grid } from "antd";
import { readingScrollGeometry } from "../../test/readingScrollGeometry";
import { Activity, StrictMode, useState } from "react";
import { getEmbeddedReading, getRecordDetail } from "../../api/atlasApi";
import {
  activityFixture,
  actorFixture,
  detailFixture,
  summaryFixture,
  knownFact,
  similarityEvidenceFixture,
} from "../../test/fixtures";
import { ReferenceBrowser } from "./ReferenceBrowser";
import { useBrowsePositions, type BrowsePositions } from "./useBrowsePositions";
import { RouterTestContext } from "../../test/router";
import { RouterContextProvider, createMemoryHistory } from "@tanstack/react-router";
import { createAtlasRouter } from "../../app/router";
import { deferred } from "../../test/deferred";
import { parentShowsActivity, useReferenceReading } from "./useReferenceReading";
import type {
  EmbeddedReadingBatchView,
  RecordDetailView,
  SearchResultRow,
  RelationshipClauseSummaryView,
} from "../../generated/atlas";

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getRecordDetail: vi.fn(),
  getEmbeddedReading: vi.fn(),
}));
const getDetail = vi.mocked(getRecordDetail);
const ghoulRootRequest = {
  record_key: "actors:ghoul",
  embedded_path: [],
  fields: [],
  source_fingerprint: null,
  passage: null,
  include_build_choices: true,
};
const getAbilities = vi.mocked(getEmbeddedReading);
const navigation = activityFixture("Jaws", "actors:ghoul").navigation;
const rows: SearchResultRow[] = [
  {
    record: summaryFixture("actors:ghoul", "Ghoul"),
    relationship_evidence: [],
    matching_sections: [{ navigation, label: "Jaws", preview: null }],
    matches: [
      {
        navigation,
        label: "Jaws",
        preview: null,
        lane: "lexical",
        lexical_rank: null,
        semantic_similarity: null,
      },
    ],
  },
  {
    record: summaryFixture("spells:heal", "Heal"),
    matches: [],
    relationship_evidence: [],
  },
];
function Harness({
  positions,
  resultRows = rows,
  relationships,
  generation = "test-generation",
  query = "jaws",
  matchDisplay = "sections",
}: {
  positions?: BrowsePositions;
  resultRows?: SearchResultRow[];
  relationships?: RelationshipClauseSummaryView[];
  generation?: string;
  query?: string;
  matchDisplay?: MatchDisplay;
}) {
  const [selected, select] = useState<string | null>(null);
  const reading = useReferenceReading();
  return (
    <ReferencePreviews>
      <ReferenceBrowser
        positions={positions}
        query={query}
        matchDisplay={matchDisplay}
        rows={resultRows}
        relationshipClauses={relationships}
        filter={
          relationships?.length
            ? {
                kind: "all_of",
                children: relationships.map((entry) => ({
                  kind: "relationship" as const,
                  relationship: entry.relationship,
                  clause_id: entry.clause_id,
                })),
              }
            : null
        }
        generation={generation}
        selectedRecordKey={selected}
        onSelect={(row, request) => {
          select(row.record.record_key);
          reading.select(request);
        }}
        reading={reading}
        onClearSelection={() => {
          select(null);
          reading.select(null);
        }}
        loading={false}
      />
    </ReferencePreviews>
  );
}
function renderBrowser() {
  return render(
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <Harness />
    </QueryClientProvider>,
  );
}

it("shows reviewed scenario context on compact reference results", () => {
  const record = {
    ...summaryFixture("actors:eltha", "Eltha"),
    kind_label: "Creature",
    level: 11,
    level_label: "Level 11",
    publication: "Cavern of Sundered Songs",
    creature_display: {
      qualifiers: [],
      scenario_context: "Party levels 9–10 (Advanced) · 11–12",
      uses: [
        { id: "party-9-10", label: "Party levels 9–10 (Advanced)" },
        { id: "party-11-12", label: "Party levels 11–12" },
      ],
    },
  };
  render(
    <QueryClientProvider client={new QueryClient()}>
      <Harness resultRows={[{ record, matches: [], relationship_evidence: [] }]} />
    </QueryClientProvider>,
  );
  const card = screen.getByRole("link", { name: /Eltha.*Creature 11/ });
  expect(card).toHaveAttribute("href", "/records/actors:eltha");
  expect(within(card).getByText("Cavern of Sundered Songs")).toBeVisible();
  expect(
    within(card).getByText(record.creature_display.scenario_context),
  ).toBeVisible();
});

afterEach(() => vi.restoreAllMocks());

beforeEach(() => {
  getDetail.mockReset();
  getAbilities.mockReset();
  getDetail.mockImplementation(({ record_key: key }) =>
    Promise.resolve(detailFixture(key)),
  );
});

it("clears a loading selection and ignores its eventual response, restoring result focus", async () => {
  vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true });
  const pending = deferred<RecordDetailView>();
  getDetail.mockReturnValue(pending.promise);
  renderBrowser();
  const row = screen.getByRole("link", { name: /^Heal/ });
  fireEvent.click(row);
  await waitFor(() => expect(getDetail).toHaveBeenCalled());
  const toolbar = document.querySelector(".reference-browser__toolbar")!;
  expect(
    within(toolbar as HTMLElement).queryByRole("link", { name: "Open full page" }),
  ).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Clear selection" }));
  expect(screen.queryByRole("button", { name: "Clear selection" })).toBeNull();
  await waitFor(() => expect(row).toHaveFocus());
  await act(async () => pending.resolve(detailFixture("spells:heal", "Heal")));
  expect(screen.queryByRole("heading", { name: "Heal" })).toBeNull();
  expect(screen.getByText("Select a record")).toBeVisible();
});

it("keeps Open full page out of the toolbar while switching to an uncached result", async () => {
  vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true });
  renderBrowser();
  fireEvent.click(screen.getByRole("link", { name: /^Heal/ }));
  await screen.findByRole("link", { name: "Open full page" });
  const pending = deferred<RecordDetailView>();
  getDetail.mockReturnValueOnce(pending.promise);
  fireEvent.click(screen.getByRole("link", { name: /^Ghoul/ }));
  await waitFor(() => expect(getDetail).toHaveBeenCalledTimes(2));
  const toolbar = document.querySelector(".reference-browser__toolbar")!;
  expect(
    within(toolbar as HTMLElement).queryByRole("link", { name: "Open full page" }),
  ).toBeNull();
  await act(async () => pending.resolve(detailFixture("actors:ghoul", "Ghoul")));
  const heading = await screen.findByRole("heading", { name: "Ghoul" });
  expect(
    within(heading.closest("header")!).getByRole("link", { name: "Open full page" }),
  ).toBeVisible();
});

it("groups full-page navigation with Explore and describes it on keyboard focus", async () => {
  vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true });
  getDetail.mockResolvedValue(detailFixture("spells:heal", "Heal"));
  renderBrowser();
  fireEvent.click(screen.getByRole("link", { name: /^Heal/ }));
  const heading = await screen.findByRole("heading", { name: "Heal" });
  const identity = within(heading.closest("header")!);
  expect(
    identity.getByRole("button", { name: "Explore related records" }),
  ).toBeVisible();
  const fullPage = identity.getByRole("link", { name: "Open full page" });
  expect(fullPage).toHaveAttribute("href", "/records/spells:heal");
  act(() => fullPage.focus());
  expect(
    await screen.findByRole("tooltip", { name: "Open full page" }),
  ).toHaveTextContent("Open full page");
});

it.each([
  "immediate strike",
  "mobile strike",
  "delayed strike",
  "delayed ability",
  "retry ability",
] as const)(
  "retains landed reading while an inline preview opens after %s content is ready",
  async (scenario) => {
    const mobile = scenario === "mobile strike";
    const delayed = scenario.startsWith("delayed") || scenario.startsWith("retry");
    vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: !mobile });
    const ability = scenario.endsWith("ability");
    const activity = {
      ...activityFixture("Jaws", "actors:ghoul"),
      kind: ability ? ("ability" as const) : ("strike" as const),
      family: ability ? "action" : "melee",
      ability_group: ability ? ("primary" as const) : null,
    };
    const parent = detailFixture(
      "actors:ghoul",
      "Ghoul",
      ability ? undefined : "rules:linked",
    );
    parent.presentation.body = {
      kind: "creature",
      value: { ...actorFixture(), activities: knownFact([activity]) },
    };
    const content = detailFixture("actors:ghoul", "Ghoul", "rules:linked");
    const batch: EmbeddedReadingBatchView = {
      artifact_generation: parent.artifact_generation,
      parent: parent.selected,
      availability: "value",
      total: 1,
      start: 0,
      end: 1,
      previous: null,
      next: null,
      entries: [
        {
          navigation: activity.navigation,
          content: content.presentation.content,
          relationships: content.relationships,
        },
      ],
    };
    getAbilities.mockResolvedValue(batch);
    getDetail.mockImplementation(({ record_key: key }) =>
      Promise.resolve(
        key === "actors:ghoul"
          ? parent
          : detailFixture(key, key === "spells:heal" ? "Heal" : "Linked rule"),
      ),
    );
    let geometry: ReturnType<typeof readingScrollGeometry> | undefined;
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    try {
      const tree = (visible: boolean) => (
        <StrictMode>
          <QueryClientProvider client={client}>
            <Activity mode={visible ? "visible" : "hidden"}>
              <Harness />
            </Activity>
          </QueryClientProvider>
        </StrictMode>
      );
      const view = render(tree(true), { wrapper: RouterTestContext });
      const reader = document.querySelector<HTMLElement>(".reference-reader__scroll")!;
      geometry = readingScrollGeometry(reader);
      const summary = screen.getByRole("link", { name: /^Ghoul/ });
      let finish: (() => void) | undefined;
      if (scenario === "delayed strike")
        getDetail.mockImplementationOnce(
          () =>
            new Promise((resolve) => {
              finish = () => resolve(parent);
            }),
        );
      fireEvent.click(summary);
      if (scenario === "delayed strike") {
        await waitFor(() => expect(finish).toBeDefined());
        expect(screen.queryByRole("region", { name: "Search matches" })).toBeNull();
        await act(async () => finish!());
      }
      await screen.findByRole("region", { name: "Search matches" });
      async function chooseMatch() {
        fireEvent.click(summary);
        const choices = await screen.findByRole("region", { name: "Search matches" });
        fireEvent.click(within(choices).getByRole("link", { name: "Jaws" }));
      }
      if (delayed && scenario !== "delayed strike") {
        const pending = () =>
          new Promise<EmbeddedReadingBatchView>((resolve) => {
            finish = () => resolve(batch);
          });
        if (ability) {
          if (scenario === "retry ability")
            getAbilities.mockRejectedValue(new Error("Ability read rejected"));
          else getAbilities.mockImplementationOnce(pending);
        }
        await chooseMatch();
        if (scenario === "retry ability") {
          await screen.findByText("Unable to load ability content");
          getAbilities.mockImplementation(pending);
          fireEvent.click(screen.getByRole("button", { name: "Retry" }));
        }
        await waitFor(() => expect(finish).toBeDefined());
        await act(async () => finish!());
      } else await chooseMatch();
      const nested = await screen.findByRole("link", { name: "Nested Rule" });
      await waitFor(() => expect(reader.scrollTop).toBe(100));
      reader.scrollTop = 425;
      fireEvent.scroll(reader);
      nested.focus();
      const parentReads = getDetail.mock.calls.filter(
        ([{ record_key: key }]) => key === "actors:ghoul",
      ).length;
      const abilityReads = getAbilities.mock.calls.length;
      fireEvent.click(nested);
      await screen.findByRole("heading", { name: "Linked rule" });
      expect(reader.scrollTop).toBe(425);
      expect(nested).toBeInTheDocument();
      fireEvent.click(screen.getByRole("button", { name: "Close reference preview" }));
      await waitFor(() => expect(nested).toHaveFocus());
      expect(reader.scrollTop).toBe(425);
      expect(
        getDetail.mock.calls.filter(([{ record_key: key }]) => key === "actors:ghoul"),
      ).toHaveLength(parentReads);
      expect(getAbilities).toHaveBeenCalledTimes(abilityReads);
      expect(document.documentElement.scrollTop).toBe(0);
      if (mobile) {
        fireEvent.click(screen.getByRole("button", { name: "Results" }));
        await waitFor(() =>
          expect(screen.getByRole("link", { name: /^Ghoul/ })).toHaveFocus(),
        );
      }
      if (scenario === "immediate strike") {
        view.rerender(tree(false));
        reader.scrollTop = 0;
        fireEvent.scroll(reader);
        view.rerender(tree(true));
        await waitFor(() => expect(reader.scrollTop).toBe(425));
      }
      // A fresh match selection still lands at its exact activity.
      await chooseMatch();
      await waitFor(() => expect(reader.scrollTop).toBe(100));
    } finally {
      geometry?.restore();
      cleanup();
      client.clear();
    }
  },
);

it("previews the whole summary without selecting on focus or inventing radio controls", async () => {
  renderBrowser();
  const link = screen.getByRole("link", { name: /Ghoul/ });
  fireEvent.focus(link);
  expect(getDetail).not.toHaveBeenCalled();
  expect(screen.queryByRole("radio")).toBeNull();
  fireEvent.click(link);
  await waitFor(() =>
    expect(getDetail).toHaveBeenCalledWith(ghoulRootRequest, expect.any(AbortSignal)),
  );
  expect(link).toHaveAttribute("aria-current", "true");
  expect(link.closest(".reference-result")).toHaveClass("reference-result--selected");
});
it.each([{ metaKey: true }, { ctrlKey: true }, { button: 1 }])(
  "preserves native modified summary navigation %j",
  (modifiers) => {
    renderBrowser();
    expect(
      fireEvent.click(screen.getByRole("link", { name: /Ghoul/ }), modifiers),
    ).toBe(true);
    expect(getDetail).not.toHaveBeenCalled();
  },
);
it("shows search context only after selection without an automatic match jump", async () => {
  renderBrowser();
  expect(screen.queryByRole("region", { name: "Search matches" })).toBeNull();
  expect(screen.queryByRole("button", { name: /matches in/ })).toBeNull();
  fireEvent.click(screen.getByRole("link", { name: /^Ghoul/ }));
  const context = await screen.findByRole("region", { name: "Search matches" });
  expect(within(context).getByRole("link", { name: "Jaws" })).toBeVisible();
  expect(getDetail).toHaveBeenCalledTimes(1);
  expect(getDetail.mock.calls[0][0]).toEqual(ghoulRootRequest);
});
it("keeps typed inline activities in their parent but excludes spells and precise passages", () => {
  const parent = detailFixture("actors:ghoul");
  parent.presentation.body = {
    kind: "creature",
    value: {
      ...actorFixture(),
      activities: knownFact([activityFixture("Jaws", "actors:ghoul")]),
    },
  };
  expect(parentShowsActivity(parent, navigation)).toBe(true);
  expect(
    parentShowsActivity(parent, { ...navigation, field: "/system/description/value" }),
  ).toBe(false);
  const other = structuredClone(parent) as RecordDetailView;
  if (other.presentation.body.kind === "creature")
    other.presentation.body.value.activities.value![0].kind = "spell";
  expect(parentShowsActivity(other, navigation)).toBe(false);
});

it("retains a precise field bookmark through Activity and lands a fresh selection", async () => {
  vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true });
  const target = {
    ...navigation,
    embedded_path: [],
    field: "/system/description/value",
  };
  const resultRows = [
    {
      ...rows[0],
      matching_sections: [{ navigation: target, label: "Description", preview: null }],
      matches: [{ ...rows[0].matches[0], navigation: target, label: "Description" }],
    },
  ];
  getDetail.mockImplementation((request) => {
    const key = request.record_key;
    const detail = detailFixture(key, "Ghoul");
    if (request?.fields?.includes(target.field)) detail.selected = target;
    return Promise.resolve(detail);
  });
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const tree = (visible: boolean) => (
    <StrictMode>
      <QueryClientProvider client={client}>
        <Activity mode={visible ? "visible" : "hidden"}>
          <Harness resultRows={resultRows} />
        </Activity>
      </QueryClientProvider>
    </StrictMode>
  );
  const view = render(tree(true), { wrapper: RouterTestContext });
  const reader = view.container.querySelector<HTMLElement>(
    ".reference-reader__scroll",
  )!;
  const geometry = readingScrollGeometry(
    reader,
    "[data-atlas-passage-target], .record-reference__content, .record-workspace__reading",
  );
  try {
    async function chooseMatch() {
      fireEvent.click(screen.getByRole("link", { name: /^Ghoul/ }));
      const choices = await screen.findByRole("region", { name: "Search matches" });
      fireEvent.click(within(choices).getByRole("link", { name: "Description" }));
      await waitFor(() => expect(reader.scrollTop).toBe(100));
    }
    await chooseMatch();
    for (const scroll of [425, 550]) {
      reader.scrollTop = scroll;
      fireEvent.scroll(reader);
      view.rerender(tree(false));
      reader.scrollTop = 0;
      fireEvent.scroll(reader);
      view.rerender(tree(true));
      await waitFor(() => expect(reader.scrollTop).toBe(scroll));
    }
    await chooseMatch();
  } finally {
    geometry.restore();
    cleanup();
    client.clear();
  }
});

it.each(["hidden", "navigation"])(
  "retains list and reader bookmarks through two Activity cycles with %s zero-scroll events",
  async (source) => {
    vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: true });
    getDetail.mockResolvedValue(detailFixture("spells:heal", "Heal"));
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    function Retained({ visible }: { visible: boolean }) {
      const positions = useBrowsePositions();
      return (
        <Activity mode={visible ? "visible" : "hidden"}>
          <Harness positions={positions} />
        </Activity>
      );
    }
    const tree = (visible: boolean) => (
      <StrictMode>
        <QueryClientProvider client={client}>
          <Retained visible={visible} />
        </QueryClientProvider>
      </StrictMode>
    );
    const router = createAtlasRouter(
      createMemoryHistory({ initialEntries: ["/search"] }),
    );
    const view = render(tree(true), {
      wrapper: ({ children }) => (
        <RouterTestContext router={router}>{children}</RouterTestContext>
      ),
    });
    fireEvent.click(screen.getByRole("link", { name: /^Heal/ }));
    await screen.findByRole("heading", { name: "Heal" });
    const list = view.container.querySelector<HTMLElement>(
      ".reference-results__scroll",
    )!;
    const reader = view.container.querySelector<HTMLElement>(
      ".reference-reader__scroll",
    )!;
    list.scrollTop = 211;
    reader.scrollTop = 400;
    fireEvent.scroll(list);
    fireEvent.scroll(reader);
    let expectedList = 211;
    let expectedReader = 400;
    for (let cycle = 0; cycle < 2; cycle++) {
      if (source === "navigation") {
        const unsubscribe = router.subscribe("onBeforeNavigate", () => {
          list.scrollTop = 0;
          reader.scrollTop = 0;
          fireEvent.scroll(list);
          fireEvent.scroll(reader);
        });
        try {
          await act(async () =>
            router.navigate({ to: cycle === 0 ? "/lists" : "/encounters" }),
          );
        } finally {
          unsubscribe();
        }
        // This harness omits Router's Transitioner; deliver its public settled event.
        act(() =>
          router.emit({
            type: "onResolved",
            toLocation: router.latestLocation,
            pathChanged: true,
            hrefChanged: true,
            hashChanged: false,
          }),
        );
        expectedList += 17;
        expectedReader += 100;
        list.scrollTop = expectedList;
        reader.scrollTop = expectedReader;
        fireEvent.scroll(list);
        fireEvent.scroll(reader);
      }
      view.rerender(tree(false));
      list.scrollTop = 0;
      reader.scrollTop = 0;
      fireEvent.scroll(list);
      fireEvent.scroll(reader);
      view.rerender(tree(true));
      await waitFor(() => {
        expect(list.scrollTop).toBe(expectedList);
        expect(reader.scrollTop).toBe(expectedReader);
      });
    }
  },
);

it.each([true, false])(
  "snapshots only visible scroll hosts before navigation (desktop=%s)",
  async (desktop) => {
    vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: desktop });
    const positions = {
      readList: () => 0,
      saveList: vi.fn(),
      readReader: () => 0,
      saveReader: vi.fn(),
      readReaderFocus: vi.fn(),
      saveReaderFocus: vi.fn(),
    };
    const router = createAtlasRouter(
      createMemoryHistory({ initialEntries: ["/search"] }),
    );
    render(
      <RouterContextProvider router={router}>
        <Harness positions={positions} />
      </RouterContextProvider>,
    );
    fireEvent.click(screen.getByRole("link", { name: /Ghoul/ }));
    await waitFor(() => expect(getDetail).toHaveBeenCalledTimes(1));
    const list = document.querySelector(".reference-results__scroll")!;
    const reader = document.querySelector(".reference-reader__scroll")!;
    list.scrollTop = 211;
    reader.scrollTop = 400;
    // Mount the transition listener only for this navigation. The isolated
    // reader doesn't own an initial route load or an application shell.
    const unsubscribe = router.history.subscribe(() => void router.load());
    try {
      await act(async () => {
        await router.navigate({ to: "/lists" });
      });
    } finally {
      unsubscribe();
    }

    if (desktop) expect(positions.saveList).toHaveBeenLastCalledWith(211);
    else expect(positions.saveList).not.toHaveBeenCalled();
    expect(positions.saveReader).toHaveBeenLastCalledWith(
      expect.stringContaining("actors:ghoul"),
      400,
    );
  },
);

it.each([true, false])(
  "preserves reader scroll and returns preview focus without changing the selected row (desktop=%s)",
  async (desktop) => {
    vi.spyOn(Grid, "useBreakpoint").mockReturnValue({ lg: desktop });
    getDetail.mockImplementation(({ record_key: key }) =>
      Promise.resolve(
        detailFixture(
          key,
          key === "actors:ghoul" ? "Ghoul" : "Linked rule",
          key === "actors:ghoul" ? "rules:linked" : undefined,
        ),
      ),
    );
    renderBrowser();
    const summary = screen.getByRole("link", { name: /Ghoul/ });
    const list = document.querySelector<HTMLElement>(".reference-results__scroll")!;
    list.scrollTop = 230;
    fireEvent.scroll(list);
    fireEvent.keyDown(summary, { key: " " });
    const nested = await screen.findByRole("link", { name: "Nested Rule" });
    const reader = document.querySelector<HTMLElement>(".reference-reader__scroll")!;
    reader.scrollTop = 425;
    fireEvent.scroll(reader);
    nested.focus();
    fireEvent.click(nested);
    await screen.findByRole("heading", { name: "Linked rule" });
    expect(summary).toHaveAttribute("aria-current", "true");
    expect(reader.scrollTop).toBe(425);
    fireEvent.click(screen.getByRole("button", { name: "Close reference preview" }));
    const returned = await screen.findByRole("link", { name: "Nested Rule" });
    await waitFor(() => expect(reader.scrollTop).toBe(425));
    await waitFor(() => expect(returned).toHaveFocus());
    if (!desktop) {
      fireEvent.click(screen.getByRole("button", { name: "Results" }));
      await waitFor(() => expect(summary).toHaveFocus());
      expect(list.scrollTop).toBe(230);
    }
  },
);

it("shows text and reference-link evidence in the selected reader without a result-row menu", async () => {
  getDetail.mockImplementation(({ record_key: key }) =>
    Promise.resolve({
      ...detailFixture(key, key === "items:armor" ? "Leather Armor" : undefined),
      artifact_generation: "generation-a",
    }),
  );
  const target = {
    record_key: "items:armor",
    embedded_path: [],
    field: null,
    passage: null,
    source_fingerprint: null,
  };
  const constraint: RelationshipClauseSummaryView = {
    clause_id: "link",
    relationship: {
      direction: "incoming",
      selection: target,
      include_contents: true,
    },

    title: "Leather Armor",
    record: summaryFixture("items:armor", "Leather Armor"),
  };
  const row: SearchResultRow = {
    ...rows[0],
    relationship_evidence: [
      {
        clause_id: "link",
        page: {
          number: 1,
          size: 3,
          count: 1,
          total: 1,
          has_more: false,
          next_page: null,
        },
        occurrences: [
          {
            source: {
              record: "actors:ghoul",
              embedded_path: [],
              field: "description",
            },
            source_navigation: navigation,
            ordinal: 0,
            origin: "prepared_content",
            kind: "uuid",
            authored_target: null,
            occurrence_path: null,
            audiences: [],
            availability: null,
            destination: { kind: "resolved_record", target },
            effect_label: null,
            source_title: "Ghoul equipment",
            target_title: "Leather Armor",
          },
        ],
      },
    ],
  };
  const view = render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <Harness
          resultRows={[row]}
          relationships={[constraint]}
          generation="generation-a"
        />
      </QueryClientProvider>
    </ConfigProvider>,
  );
  expect(screen.queryByRole("button", { name: /matches in/ })).toBeNull();
  expect(screen.queryByRole("link", { name: "Ghoul equipment" })).toBeNull();
  fireEvent.click(screen.getByRole("link", { name: /^Ghoul/ }));
  expect(await screen.findByRole("link", { name: "Ghoul equipment" })).toBeVisible();
  const context = screen.getByRole("region", { name: "Search matches" });
  expect(within(context).getByRole("link", { name: "Jaws" })).toBeVisible();
  expect(screen.getByRole("link", { name: "Leather Armor" })).toBeVisible();
  expect(view.container).not.toHaveTextContent("Text reference");
  const targetLink = screen.getByRole("link", { name: "Leather Armor" });
  fireEvent.click(targetLink);
  const reference = await screen.findByRole("dialog", { name: "Leather Armor" });
  expect(reference).toBeVisible();
  fireEvent.click(
    within(reference).getByRole("button", {
      name: "Close reference preview",
    }),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.getByRole("region", { name: "Search matches" })).toBeVisible();
  expect(
    view.container.querySelector('[data-record-key="actors:ghoul"]'),
  ).toHaveAttribute("aria-current", "true");
});

it("keeps similarity evidence in the selected reader and uses shared exact match navigation and seed Drawer return", async () => {
  const candidate = {
    ...rows[0].matches[0].navigation,
    embedded_path: [],
    field: "/system/description/value",
    source_fingerprint: "candidate-source",
  };
  const seed = {
    ...candidate,
    record_key: "hazards:brown-mold",
    source_fingerprint: "seed-source",
  };
  const resultRows = [
    { ...rows[0], similarity: similarityEvidenceFixture(candidate, seed) },
  ];
  getDetail.mockImplementation((request) => {
    const key = request.record_key;
    const detail = detailFixture(key, key === seed.record_key ? "Brown Mold" : "Ghoul");
    if (request?.fields?.includes(candidate.field))
      detail.selected = key === seed.record_key ? seed : candidate;
    return Promise.resolve(detail);
  });
  const view = render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <QueryClientProvider
        client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
      >
        <Harness matchDisplay="detailed" resultRows={resultRows} query="" />
      </QueryClientProvider>
    </ConfigProvider>,
  );
  expect(
    screen.queryByRole("button", { name: /Why this match|matches in/ }),
  ).toBeNull();
  expect(screen.queryByRole("region", { name: "Similarity comparison" })).toBeNull();
  fireEvent.click(screen.getByRole("link", { name: /^Ghoul/ }));
  let context = await screen.findByRole("region", { name: "Similarity comparison" });
  const seedLink = within(context).getByRole("link", { name: "Seed description" });
  seedLink.focus();
  fireEvent.click(seedLink);
  const drawer = await screen.findByRole("dialog", { name: "Brown Mold" });
  expect(drawer).toBeVisible();
  expect(getDetail).toHaveBeenCalledWith(
    expect.objectContaining({
      fields: [seed.field],
      source_fingerprint: seed.source_fingerprint,
    }),
    expect.any(AbortSignal),
  );
  expect(
    view.container.querySelector('[data-record-key="actors:ghoul"]'),
  ).toHaveAttribute("aria-current", "true");
  fireEvent.click(
    within(drawer).getByRole("button", { name: "Close reference preview" }),
  );
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  await waitFor(() => expect(seedLink).toHaveFocus());
  const candidateLink = within(context).getByRole("link", {
    name: "Candidate description",
  });
  candidateLink.focus();
  fireEvent.click(candidateLink);
  await waitFor(() =>
    expect(screen.queryByRole("region", { name: "Similarity comparison" })).toBeNull(),
  );
  expect(getDetail).toHaveBeenCalledWith(
    expect.objectContaining({
      fields: [candidate.field],
      source_fingerprint: candidate.source_fingerprint,
    }),
    expect.any(AbortSignal),
  );
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  context = await screen.findByRole("region", { name: "Similarity comparison" });
  await waitFor(() =>
    expect(
      within(context).getByRole("link", { name: "Candidate description" }),
    ).toHaveFocus(),
  );
});

it("withholds similarity reader context from an unmatched result generation", async () => {
  const resultRows = [
    { ...rows[0], similarity: similarityEvidenceFixture(navigation, null) },
  ];
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const browser = (generation: string) => (
    <QueryClientProvider client={client}>
      <Harness
        matchDisplay="detailed"
        resultRows={resultRows}
        query=""
        generation={generation}
      />
    </QueryClientProvider>
  );
  const view = render(browser("test-generation"));
  fireEvent.click(screen.getByRole("link", { name: /^Ghoul/ }));
  await screen.findByRole("region", { name: "Similarity comparison" });
  view.rerender(browser("another-generation"));
  expect(screen.queryByRole("region", { name: "Similarity comparison" })).toBeNull();
  view.rerender(browser("test-generation"));
  expect(screen.getByRole("region", { name: "Similarity comparison" })).toBeVisible();
});

it("hides reader match context without refetching or replacing the selected document", async () => {
  getDetail.mockResolvedValue(detailFixture("actors:ghoul", "Ghoul"));
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const view = render(
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>,
  );
  fireEvent.click(screen.getByRole("link", { name: /^Ghoul/ }));
  const heading = await screen.findByRole("heading", { name: "Ghoul" });
  expect(heading).toBeVisible();
  expect(await screen.findByRole("region", { name: "Search matches" })).toBeVisible();
  const calls = getDetail.mock.calls.length;
  view.rerender(
    <QueryClientProvider client={client}>
      <Harness matchDisplay="hidden" />
    </QueryClientProvider>,
  );
  expect(screen.getByRole("heading", { name: "Ghoul" })).toBe(heading);
  expect(heading).toBeVisible();
  expect(screen.queryByRole("region", { name: "Search matches" })).toBeNull();
  expect(screen.queryByRole("region", { name: "Similarity comparison" })).toBeNull();
  expect(getDetail).toHaveBeenCalledTimes(calls);
  view.rerender(
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>,
  );
  expect(screen.getByRole("region", { name: "Search matches" })).toBeVisible();
  expect(getDetail).toHaveBeenCalledTimes(calls);
});
