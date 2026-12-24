import {
  InfiniteQueryObserver,
  QueryClient,
  QueryClientProvider,
} from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { getProgression, getProgressionSubject } from "../../api/atlasApi";
import { progressionSearch } from "../../app/progressionLocation";
import { createAtlasRouter } from "../../app/router";
import { ProgressionPage } from "../../features/progression/ProgressionPage";
import type {
  ProgressionSubject,
  ProgressionChoiceSourceView,
  ProgressionAccessEntryView,
  ProgressionSubjectResponse,
  ProgressionSubjectResult,
} from "../../generated/atlas";
import { RouterTestContext } from "../../test/router";
import { rootNavigation } from "./useReferenceReading";
import {
  choiceOverviewQuery,
  optionPagesQuery,
  requirementOverviewQuery,
  requirementListConnectionsQuery,
  requirementConnectionsQuery,
} from "./recordExploreQueries";

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getProgressionSubject: vi.fn(),
  getProgression: vi.fn(),
}));

vi.mock("./ProgressionGraphCanvas", () => ({
  ignorePointerFocusForTooltip: () => {},
  ProgressionGraphCanvas: () => <div data-testid="painted-graph" />,
}));

const generation = "test";
const subject = { kind: "choice" as const, key: "deity" };
const node = { subject, label: "Choose a deity" };
function source(label: string, scope: string): ProgressionChoiceSourceView {
  const record_key = "classes:" + label;
  return {
    provider: {
      label,
      subject: { kind: "record", record_key },
      navigation: rootNavigation(record_key),
    },
    choice: {
      witness: "test:decision",
      role: "decision",
      subject,
      title: node.label,
      visit_scope: scope,
      qualifications: ["Choose through " + label + "."],
    },
  };
}
const cleric = source("Cleric", "one"),
  avenger = source("Avenger", "two");
function candidate(
  title: string,
  active: ProgressionChoiceSourceView,
): ProgressionAccessEntryView {
  return {
    title,
    id: title,
    context: [],
    navigation: rootNavigation("deities:" + title),
    level: null,
    routes: [
      {
        id: title,
        kind: "offer",
        label: "Choice",
        provider: active.provider.navigation!.record_key,
        target: "deities:" + title,
        mechanism: { kind: "build_choice", choice: subject.key, picks: 1 },
      },
    ],
    requirements: { kind: "included", tree: [], witnesses: [] },
    option_count: 1,
    visit_scope: "member:" + title,
    facts: [
      {
        witness: "test:fact",
        role: "fact",
        title: "Worship " + title,
        subject: { kind: "requirement", key: "worship" },
        visit_scope: "fact:" + title,
      },
    ],
  };
}
function overview(active?: ProgressionChoiceSourceView): ProgressionSubjectResponse {
  const result: ProgressionSubjectResult = {
    kind: "choice_overview",
    node: { ...node, visit_scope: active?.choice.visit_scope },
    sources: { entries: [cleric, avenger], next_offset: null },
    ...(active
      ? {
          active,
          options: {
            entries: [candidate(active === cleric ? "Torag" : "Angradd", active)],
            next_offset: null,
          },
        }
      : {}),
  };
  return {
    artifact_generation: generation,
    key: subject.key,
    visit_scope: active?.choice.visit_scope,
    result,
  };
}
function setup(
  scope?: string,
  target: ProgressionSubject = subject,
  view: "list" | "graph" = "list",
) {
  const params = {
    ...progressionSearch({ ...target, visit_scope: scope }, view),
    view,
  };
  const url =
    "/characters/progression?" +
    new URLSearchParams(
      Object.entries(params).map(([key, value]) => [key, String(value)]),
    ).toString();
  const router = createAtlasRouter(createMemoryHistory({ initialEntries: [url] }));
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  client.setQueryData(["rejected-reference-generations"], []);
  client.setQueryData(["readiness"], { artifact_generation: generation });
  render(
    <QueryClientProvider client={client}>
      <RouterTestContext router={router}>
        <ProgressionPage />
      </RouterTestContext>
    </QueryClientProvider>,
  );
  return router;
}
beforeEach(() => {
  vi.mocked(getProgressionSubject).mockReset();
  vi.mocked(getProgression).mockReset();
});
it("offers routes on a direct visit without inventing a selected path, or a rules document", async () => {
  vi.mocked(getProgressionSubject).mockResolvedValue(overview());
  setup();
  const paths = await screen.findByRole("region", { name: "Available through" });
  expect(
    within(paths).getAllByRole("link", { name: /View options through/ }),
  ).toHaveLength(2);
  expect(screen.queryByRole("region", { name: "Options" })).toBeNull();
  expect(screen.queryByRole("link", { name: "Read record" })).toBeNull();
  expect(screen.getByRole("radio", { name: "Graph" })).toBeEnabled();
  expect(getProgressionSubject).toHaveBeenCalledTimes(1);
});

it("keeps the current path and rows together while the next route is pending and restores the exact opener on Back", async () => {
  let finish!: (response: ProgressionSubjectResponse) => void;
  const pending = new Promise<ProgressionSubjectResponse>((resolve) => {
    finish = resolve;
  });
  vi.mocked(getProgressionSubject)
    .mockResolvedValueOnce(overview(cleric))
    .mockReturnValueOnce(pending);
  const router = setup("one");
  const options = await screen.findByRole("region", { name: "Options" });
  const link = within(options).getByRole("link", { name: "Torag" });
  expect(link).toHaveAttribute(
    "href",
    expect.stringMatching(/record=.+&scope=.+&view=list/),
  );
  expect(within(options).getByRole("link", { name: "Read Torag" })).toHaveAttribute(
    "href",
    "/records/deities:Torag",
  );
  expect(within(options).getByText("Leads to 1 option")).toBeVisible();
  expect(within(options).getByRole("link", { name: "Worship Torag" })).toHaveAttribute(
    "href",
    expect.stringMatching(/requirement=.+&scope=/),
  );
  const opener = screen.getByRole("link", { name: "View options through Avenger" });
  fireEvent.click(opener);
  await waitFor(() => expect(getProgressionSubject).toHaveBeenCalledTimes(2));
  expect(link).toBeVisible();
  expect(screen.getByText("Current path").closest("li")).toHaveTextContent("Cleric");
  finish(overview(avenger));
  expect(await screen.findByRole("link", { name: "Angradd" })).toBeVisible();
  expect(screen.queryByRole("link", { name: "Torag" })).toBeNull();
  expect(screen.getByText("Current path").closest("li")).toHaveTextContent("Avenger");
  router.history.back();
  await waitFor(() =>
    expect(
      screen.getByRole("link", { name: "View options through Avenger" }),
    ).toHaveFocus(),
  );
  expect(screen.getByRole("link", { name: "Torag" })).toBeVisible();
});

it("rejects a mismatched or partially counted choice page before it can replace the previous visit", async () => {
  const client = new QueryClient();
  const view = overview(cleric);
  if (view.result.kind !== "choice_overview" || !view.result.options) throw new Error();
  const read = () =>
    client.fetchQuery(choiceOverviewQuery(subject.key, generation, "one"));
  vi.mocked(getProgressionSubject)
    .mockResolvedValueOnce({ ...view, visit_scope: "two" })
    .mockResolvedValueOnce({
      ...view,
      result: { ...view.result, options: { ...view.result.options, next_offset: 5 } },
    })
    .mockResolvedValueOnce({ ...view, result: { ...view.result, active: avenger } });
  for (let i = 0; i < 3; i++)
    await expect(read()).rejects.toThrow("Invalid progression response");
});

it("isolates requirement reads across scopes and keeps the typed continuation offset", async () => {
  const client = new QueryClient();
  const page = { links: [], dependents: [] };
  const key = "rank";
  vi.mocked(getProgressionSubject).mockImplementation(async (request) => ({
    artifact_generation: generation,
    key,
    visit_scope: request.visit_scope,
    result:
      request.read.kind === "connections"
        ? { ...request.read, page }
        : {
            kind: "overview",
            node: {
              subject: { kind: "requirement", key },
              label: "Master",
              visit_scope: request.visit_scope,
            },
            incoming: page,
            outgoing: page,
          },
  }));
  await client.fetchQuery(requirementOverviewQuery(key, generation, { scope: "one" }));
  await client.fetchQuery(requirementOverviewQuery(key, generation));
  await client.fetchQuery(
    requirementListConnectionsQuery(key, generation, "outgoing", 100, "one"),
  );
  await client.fetchQuery(
    requirementConnectionsQuery(key, generation, "outgoing", 100),
  );
  await client.fetchQuery(
    requirementListConnectionsQuery(key, generation, "incoming", 100, "one"),
  );
  const calls = vi.mocked(getProgressionSubject).mock.calls.map(([request]) => request);
  expect(calls).toHaveLength(5);
  for (const i of [0, 2])
    expect(calls[i]).toMatchObject({
      include_build_choices: true,
      include_option_counts: true,
      visit_scope: "one",
    });
  for (const i of [1, 3])
    expect(calls[i]).toEqual({
      artifact_generation: generation,
      key,
      read: calls[i].read,
      include_build_choices: true,
      include_option_counts: true,
    });
  expect(calls[2].read).toEqual({
    kind: "connections",
    offset: 100,
    direction: "outgoing",
  });
  expect(calls[4]).toMatchObject({
    visit_scope: "one",
    include_option_counts: true,
    include_build_choices: true,
  });
});

it("keeps a later active source available once and pages candidates only for that source", async () => {
  const view = overview(cleric);
  if (view.result.kind !== "choice_overview" || !view.result.options) throw new Error();
  const page = Array.from({ length: 72 }, (_, i) => candidate("Deity" + i, cleric));
  view.result.options = { entries: page, next_offset: 72 };
  view.result.sources = {
    entries: Array.from({ length: 72 }, (_, i) => source("Class" + i, "other" + i)),
    next_offset: 72,
  };
  let resume!: () => void;
  const pending = new Promise<void>((resolve) => {
    resume = resolve;
  });
  vi.mocked(getProgressionSubject).mockImplementation(
    async ({ read, visit_scope, key }) => {
      if (read.kind === "choice_overview") return view;
      await pending;
      if (read.kind === "choice_sources")
        return {
          key,
          artifact_generation: generation,
          visit_scope,
          result: { ...read, page: { entries: [cleric], next_offset: null } },
        };
      if (read.kind === "choice_options")
        return {
          key,
          artifact_generation: generation,
          visit_scope,
          result: {
            ...read,
            page: { entries: [candidate("Torag", cleric)], next_offset: null },
          },
        };
      throw new Error("Unexpected subject read");
    },
  );
  setup("one");
  expect(await screen.findByText("Current path")).toBeVisible();
  expect(screen.getByText("Deity71")).toBeVisible();
  await waitFor(() => expect(getProgressionSubject).toHaveBeenCalledTimes(3));
  const reads = vi
    .mocked(getProgressionSubject)
    .mock.calls.slice(1)
    .map(([query]) => query);
  expect(reads).toEqual(
    expect.arrayContaining(
      ["choice_options", "choice_sources"].map((kind) => ({
        key: subject.key,
        artifact_generation: generation,
        visit_scope: "one",
        include_build_choices: true,
        include_option_counts: true,
        read: { kind, offset: 72 },
      })),
    ),
  );
  resume();
  expect(await screen.findByText("Torag")).toBeVisible();
  expect(screen.getAllByText("Cleric")).toHaveLength(1);
  expect(screen.getAllByText("Current path")).toHaveLength(1);
});

it("rejects candidates attributed to a different provider", async () => {
  const view = overview(cleric);
  if (view.result.kind !== "choice_overview" || !view.result.options) throw new Error();
  view.result.options.entries = [candidate("Torag", avenger)];
  vi.mocked(getProgressionSubject).mockResolvedValueOnce(view);
  await expect(
    new QueryClient().fetchQuery(choiceOverviewQuery(subject.key, generation, "one")),
  ).rejects.toThrow("Invalid progression response");
});

it("opens only the candidate’s own scoped Required by branch in the shared List", async () => {
  const view = overview(cleric);
  if (view.result.kind !== "choice_overview" || !view.result.options) throw new Error();
  view.result.options.entries[0].has_prerequisite_dependents = true;
  vi.mocked(getProgressionSubject).mockResolvedValueOnce(view);
  vi.mocked(getProgression).mockResolvedValueOnce({
    artifact_generation: generation,
    visit_scope: "member:Torag",
    record: { title: "Torag", navigation: rootNavigation("deities:Torag") },
    result: {
      kind: "required_by",
      page: {
        entries: [
          {
            title: "Later feat",
            navigation: rootNavigation("feats:Later"),
            witnesses: [],
            requirements: [],
          },
        ],
      },
    },
  });
  setup("one");
  fireEvent.click(await screen.findByRole("button", { name: "Expand Torag" }));
  expect(await screen.findByRole("link", { name: "Later feat" })).toBeVisible();
  expect(
    screen.getByRole("heading", { name: "Required by", level: 4 }),
  ).not.toHaveAttribute("data-list-section");
  expect(getProgression).toHaveBeenCalledTimes(1);
  expect(vi.mocked(getProgression).mock.calls[0][0]).toMatchObject({
    record_key: "deities:Torag",
    visit_scope: "member:Torag",
    read: { kind: "required_by", offset: 0 },
    include_option_counts: true,
  });
});

it("keeps the scoped fact overview across Graph and List", async () => {
  const fact = { kind: "requirement" as const, key: "worship" };
  const page = { links: [], dependents: [] };
  vi.mocked(getProgressionSubject).mockImplementation(async ({ key, visit_scope }) => {
    return {
      key,
      visit_scope,
      artifact_generation: generation,
      result: {
        kind: "overview",
        node: {
          subject: fact,
          label: "Worship",
          visit_scope,
          qualifications: visit_scope ? ["With Torag selected."] : [],
        },
        incoming: {
          ...page,
          facts: visit_scope
            ? [
                {
                  witness: "test:decision",
                  role: "decision" as const,
                  subject,
                  title: "Choose a deity",
                  visit_scope: "worship:Torag",
                },
              ]
            : [],
        },
        outgoing: page,
      },
    };
  });
  const router = setup("Torag", fact);
  const link = await screen.findByRole("link", { name: "Choose a deity" });
  const original = router.state.location.href;
  expect(link).toHaveAttribute(
    "href",
    expect.stringMatching(/choice=.+&scope=.+&view=list/),
  );
  fireEvent.click(screen.getByRole("radio", { name: "Graph" }));
  expect(
    await screen.findByTestId("painted-graph", {}, { timeout: 5000 }),
  ).toBeVisible();
  expect(
    vi.mocked(getProgressionSubject).mock.calls.map(([request]) => request),
  ).toMatchObject([
    {
      key: fact.key,
      visit_scope: "Torag",
      include_build_choices: true,
      include_option_counts: true,
    },
  ]);
  expect(router.state.location.href).toEqual(
    original.replace("view=list", "view=graph"),
  );
  fireEvent.click(screen.getByRole("radio", { name: "List" }));
  expect(await screen.findByText("With Torag selected.")).toBeVisible();
  expect(router.state.location.href).toEqual(original);
  expect(getProgressionSubject).toHaveBeenCalledTimes(1);
});

it("opens a scoped record directly in Graph without redirecting to List", async () => {
  const record_key = "deities:Torag";
  const record = { navigation: rootNavigation(record_key), title: "Torag" };
  vi.mocked(getProgression).mockImplementation(async ({ read, visit_scope }) => {
    const base = { record, visit_scope, artifact_generation: generation };
    switch (read.kind) {
      case "graph_root":
        return {
          ...base,
          result: {
            kind: "graph_root",
            prerequisites: [],
            workspace_header: { has_progression: true },
          },
        };
      case "overview":
        return {
          ...base,
          result: {
            kind: "overview",
            prerequisites: [],
            required_by: { entries: [] },
            ancestry_feat_pools: [],
            access_pools: [],
            available_through: {
              access_providers: { entries: [] },
              ancestry_routes: { entries: [] },
            },
            workspace_header: { has_progression: true },
            qualifications: ["Through Cleric"],
          },
        };
      case "family":
        return {
          ...base,
          result: { kind: "family", details: { kind: "other" }, feat_pools: [] },
        };
      case "graph":
        return {
          ...base,
          result: {
            ...read,
            subject: { kind: "record", record_key },
            page: { links: [], dependents: [] },
          },
        };
      default:
        throw new Error("Unexpected request");
    }
  });
  const router = setup("member:Torag", { kind: "record", record_key }, "graph");
  expect(await screen.findByTestId("painted-graph")).toBeVisible();
  expect(router.state.location.href).toMatch(/record=.+&scope=.+&view=graph/);
  expect(router.history.canGoBack()).toBe(false);
  expect(screen.getByRole("radio", { name: "Graph" })).toBeChecked();
  expect(vi.mocked(getProgression).mock.calls[0][0]).toMatchObject({
    visit_scope: "member:Torag",
    read: { kind: "graph_root" },
  });
  expect(screen.getAllByRole("link", { name: "Read record" })[0]).toBeVisible();
  expect(
    vi
      .mocked(getProgression)
      .mock.calls.filter(([request]) => request.read.kind === "graph_root"),
  ).toHaveLength(1);
});

it.each(["deity", "bard-muse", undefined])(
  "checks the original decision on a record continuation with choice %s",
  async (choice) => {
    const owner = { kind: "record" as const, record_key: "classes:Cleric" };
    const first = { entries: [candidate("Torag", cleric)], next_offset: 1 };
    const row = candidate("Cayden", cleric);
    row.routes[0].mechanism = { kind: "build_choice", picks: 1, choice };
    vi.mocked(getProgression).mockResolvedValueOnce({
      artifact_generation: generation,
      record: { title: "Cleric", navigation: rootNavigation(owner.record_key) },
      result: {
        kind: "direct_options",
        offset: 1,
        page: { entries: [row], next_offset: null },
      },
    });
    const observer = new InfiniteQueryObserver(
      new QueryClient(),
      optionPagesQuery(owner, generation, undefined, first),
    );
    const result = observer.fetchNextPage({ throwOnError: true });
    if (choice === subject.key) {
      expect((await result).data?.pages[1].entries).toEqual([row]);
    } else {
      await expect(result).rejects.toThrow("Invalid progression response");
      expect(observer.getCurrentResult().data?.pages).toEqual([first]);
    }
  },
);
