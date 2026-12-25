import {
  InfiniteQueryObserver,
  QueryClient,
  QueryClientProvider,
} from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { getProgression } from "../../api/atlasApi";
import { emptyPathContext, membershipContextPage } from "../../test/progression";
import {
  inputOptionsQuery,
  membershipPageQuery,
  progressionContextQuery,
} from "./progressionContextQueries";
const { getProgressionSubject, pathRead } = vi.hoisted(() => ({
  getProgressionSubject:
    vi.fn<typeof import("../../api/atlasApi").getProgressionSubject>(),
  pathRead: vi.fn<typeof import("../../api/atlasApi").getProgressionSubject>(),
}));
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
  getProgressionSubject: (...args: Parameters<typeof getProgressionSubject>) =>
    args[0].read.kind === "path_context" || args[0].read.kind === "input_options"
      ? pathRead(...args)
      : getProgressionSubject(...args),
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
    actions: [
      {
        title,
        witness: "member:" + title,
        role: "decision",
        subject: { kind: "record", record_key: "deities:" + title },
        visit_scope: "member:" + title,
        option_count: 1,
      },
    ],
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
  pathRead.mockReset().mockImplementation(emptyPathContext);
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

it("offers later paths in the graph inspector without a mounted List", async () => {
  const view = overview(cleric);
  if (view.result.kind !== "choice_overview") throw new Error();
  view.result.sources = {
    entries: Array.from({ length: 72 }, (_, i) => source("Class" + i, "other" + i)),
    next_offset: 72,
  };
  vi.mocked(getProgressionSubject).mockImplementation(
    async ({ read, visit_scope, key }) => {
      if (read.kind === "choice_overview") return view;
      if (read.kind === "choice_sources" && read.offset === 72)
        return {
          key,
          artifact_generation: generation,
          visit_scope,
          result: { ...read, page: { entries: [cleric, avenger], next_offset: null } },
        };
      throw new Error("Unexpected subject read");
    },
  );
  setup("one", subject, "graph");
  (await screen.findByText("Other paths")).click();
  expect(
    await screen.findByRole("link", { name: "View options through Avenger" }),
  ).toBeVisible();
  expect(
    screen.queryByRole("link", { name: "View options through Cleric" }),
  ).toBeNull();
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

function mockScopedRecord() {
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
  return { kind: "record", record_key } as const;
}
it("opens a scoped record directly in Graph without redirecting to List", async () => {
  const router = setup("member:Torag", mockScopedRecord(), "graph");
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

function pendingSubject() {
  let resolve!: (result: ProgressionSubjectResponse) => void;
  const promise = new Promise<ProgressionSubjectResponse>((done) => {
    resolve = done;
  });
  return { resolve, promise };
}

const pool = { kind: "pool", key: "pool:elf" } as const;
const broad = "Elven Lore";
const restricted = "Ancestral Longevity";
function poolView(scope?: string): ProgressionSubjectResponse {
  const option: ProgressionAccessEntryView = {
    ...candidate(scope ? restricted : broad, cleric),
    level: 1,
    navigation: rootNavigation("feats:elf"),
    routes: [],
    actions: undefined,
    facts: undefined,
  };
  return {
    key: pool.key,
    visit_scope: scope,
    artifact_generation: generation,
    result: {
      kind: "choice_overview",
      node: { subject: pool, label: "Elf feats", visit_scope: scope },
      sources: { entries: [] },
      options: { entries: [option] },
    },
  };
}

it("opens the collection through the single answer title and keeps Read separate", async () => {
  const view = overview(cleric);
  if (view.result.kind !== "choice_overview" || !view.result.options) throw new Error();
  view.result.options.entries[0] = {
    ...candidate("Elf", cleric),
    option_count: undefined,
    actions: [
      {
        subject: pool,
        visit_scope: "adopted",
        witness: "adopted-elf",
        role: "pool",
        title: "Elf feats",
        option_count: 50,
      },
    ],
  };
  getProgressionSubject
    .mockResolvedValueOnce(view)
    .mockResolvedValueOnce(poolView("adopted"));
  pathRead.mockImplementation(async (request) => {
    const view = await emptyPathContext(request);
    if (view.result.kind === "path_context" && request.key === pool.key) {
      view.result.context.exits = [
        {
          role: "reference",
          title: "View full Elf progression",
          subject: { kind: "record", record_key: "ancestries:elf" },
          witness: "record",
        },
        {
          role: "pool",
          title: "Browse all Elf feats",
          subject: pool,
          witness: "general",
        },
      ];
    }
    return view;
  });
  const router = setup("one");
  const elf = await screen.findByRole("link", { name: "Elf" });
  expect(elf).toHaveAttribute(
    "href",
    expect.stringMatching(/pool=.+&scope=.+&view=list/),
  );
  expect(elf.closest("li")).toHaveTextContent("Leads to 50 options");
  expect(screen.getByRole("link", { name: "Read Elf" })).toHaveAttribute(
    "href",
    "/records/deities:Elf",
  );
  expect(screen.queryByText(/ancestry feats only/)).toBeNull();
  fireEvent.click(elf);
  expect(await screen.findByRole("link", { name: restricted })).toBeVisible();
  expect(router.state.location.href).toMatch(/pool=.+&scope=.+&view=list/);
  expect(screen.queryByText("Select a path to view its options.")).toBeNull();
  expect(screen.queryByRole("region", { name: "Available through" })).toBeNull();
  expect(
    screen.getByRole("link", { name: "View full Elf progression" }),
  ).toHaveAttribute(
    "href",
    expect.stringMatching(/record=ancestries%3Aelf&view=list$/),
  );
  expect(screen.getByRole("link", { name: "Browse all Elf feats" })).toHaveAttribute(
    "href",
    expect.stringMatching(/pool=[^&]+&view=list$/),
  );
});

it("keeps the active offer and its qualifications once above members and other paths", async () => {
  const result = poolView("adopted");
  if (result.result.kind !== "choice_overview") throw new Error();
  const path = source("Adopted Ancestry", "adopted");
  const other = source("Different offer", "other");
  for (const provider of [path, other]) {
    provider.choice = {
      ...provider.choice,
      role: "pool",
      subject: pool,
      title: "Elf feats",
    };
  }
  const term = "A physical feature may be required.";
  path.choice.qualifications = [term];
  result.result.active = path;
  result.result.node.qualifications = [term, "Additional condition."];
  result.result.sources.entries = [other, path];
  getProgressionSubject.mockResolvedValue(result);
  setup("adopted", pool);
  const current = await screen.findByRole("link", { name: "Adopted Ancestry" });
  const options = screen.getByRole("region", { name: "Options" });
  const others = screen.getByRole("region", { name: "Other paths" });
  expect(current).toAppearBefore(options);
  expect(screen.getByText(term)).toAppearBefore(options);
  expect(screen.getByText("Additional condition.")).toAppearBefore(options);
  expect(options).toAppearBefore(others);
  expect(
    within(others).getByRole("link", { name: "View options through Different offer" }),
  ).toBeVisible();
});

it.each([undefined, "primal-grant"])(
  "presents spell members under one canonical requirement in scope %s",
  async (scope) => {
    const spellList = { kind: "requirement", key: "primal" } as const;
    const node = { subject: spellList, label: "Primal spells", visit_scope: scope };
    pathRead.mockImplementation(async (request) => {
      const result = await emptyPathContext(request);
      if (result.result.kind !== "path_context") throw new Error();
      result.result.context.pools = [
        {
          subject: spellList,
          title: node.label,
          role: "pool",
          visit_scope: scope,
          witness: "list",
        },
      ];
      if (scope)
        result.result.context.exits = [
          {
            subject: spellList,
            title: "View full spell list in Progression",
            role: "pool",
            witness: "general",
          },
        ];
      return result;
    });
    getProgressionSubject.mockImplementation(async ({ read, key, visit_scope }) => {
      const response = { key, visit_scope, artifact_generation: generation };
      if (read.kind === "overview") {
        const empty = { links: [], dependents: [] };
        return {
          ...response,
          result: { kind: "overview", node, incoming: empty, outgoing: empty },
        };
      }
      if (read.kind !== "choice_overview") throw new Error();
      const member = {
        ...candidate("Air Bubble", cleric),
        navigation: rootNavigation("spells:air-bubble"),
        actions: undefined,
        routes: [],
        facts: undefined,
      };
      return {
        ...response,
        result: {
          kind: "choice_overview",
          node,
          sources: { entries: [] },
          options: { entries: [member] },
        },
      };
    });
    const router = setup(scope, spellList);
    expect(await screen.findByRole("link", { name: "Air Bubble" })).toBeVisible();
    expect(screen.queryByText("No known connections.")).toBeNull();
    expect(screen.queryByText("View general requirement")).toBeNull();
    expect(screen.queryByRole("region", { name: "Option pools" })).toBeNull();
    if (scope)
      expect(
        screen.getByRole("link", { name: "View full spell list in Progression" }),
      ).toBeVisible();
    expect(router.state.location.href).toContain("requirement=cHJpbWFs");
    expect(
      getProgressionSubject.mock.calls.map(([request]) => [
        request.key,
        request.read.kind,
        request.visit_scope,
      ]),
    ).toEqual([
      ["primal", "overview", scope],
      ["primal", "choice_overview", scope],
    ]);
  },
);

it("keeps separate slot actions and counts under one answer and one Read", async () => {
  const view = poolView();
  if (view.result.kind !== "choice_overview" || !view.result.options) throw new Error();
  const member = view.result.options.entries[0];
  member.option_count = 99;
  member.actions = [1, 2].map((slot) => ({
    subject: { kind: "record", record_key: "feats:elf" },
    title: "Slot " + slot,
    role: "decision",
    option_count: slot,
    witness: "slot-" + slot,
    visit_scope: "slot-" + slot,
    qualifications: ["Available at level " + slot],
  }));
  getProgressionSubject.mockResolvedValue(view);
  setup(undefined, pool);
  const options = await screen.findByRole("region", { name: "Options" });
  const first = within(options).getByRole("link", { name: broad + " · Slot 1" });
  const other = within(options).getByRole("link", { name: broad + " · Slot 2" });
  expect(first.getAttribute("href")).not.toEqual(other.getAttribute("href"));
  expect(first.closest("li")).toHaveTextContent("Leads to 1 option");
  expect(other.closest("li")).toHaveTextContent("Available at level 2");
  expect(within(options).queryByRole("link", { name: broad })).toBeNull();
  expect(within(options).getAllByRole("link", { name: "Read " + broad })).toHaveLength(
    1,
  );
  expect(options).not.toHaveTextContent("99 options");
});

const values = [
  { key: "wizard", title: "Wizard" },
  { key: "fighter", title: "Fighter" },
];
function contextRead(scope?: string, previous?: string): ProgressionSubjectResponse {
  return {
    artifact_generation: generation,
    key: pool.key,
    visit_scope: previous,
    result: {
      kind: "path_context",
      context: {
        target: pool,
        option_count: scope ? 5 : 212,
        visit_scope: scope,
        controls: [
          {
            key: "class",
            label: "Your class",
            placeholder: "Any class",
            multiple: false,
            selected: values.filter((v) => v.key === scope),
            options: values,
          },
        ],
      },
    },
  };
}
async function chooseClass(title: string) {
  const field = await screen.findByRole("combobox", { name: "Your class" });
  fireEvent.mouseDown(field);
  const option = await screen.findByText(title, {
    selector: ".ant-select-item-option-content",
  });
  fireEvent.click(option);
  return field;
}

it("stages a resolved edit once, updates options and count together, then restores each visit", async () => {
  const wait = pendingSubject();
  pathRead.mockImplementation(async ({ read, visit_scope }) => {
    if (read.kind !== "path_context") throw new Error();
    return contextRead(read.edit?.value, visit_scope);
  });
  getProgressionSubject.mockImplementation(async ({ visit_scope }) =>
    visit_scope ? wait.promise : poolView(),
  );
  const router = setup(undefined, pool);
  const original = router.state.location.href;
  const field = await chooseClass("Wizard");
  expect(field).toHaveAttribute("autocomplete", "off");
  expect(field).toHaveAttribute("autocorrect", "off");
  expect(field).toHaveAttribute("spellcheck", "false");
  await waitFor(() => expect(getProgressionSubject).toHaveBeenCalledTimes(2));
  expect(router.state.location.href).toBe(original);
  expect(screen.getByRole("link", { name: broad })).toBeVisible();
  expect(screen.getByText("Leads to 212 options")).toBeVisible();
  expect(screen.getByRole("group", { name: "Current path" })).toHaveTextContent(
    "Wizard…",
  );
  expect(screen.queryByRole("button", { name: "Clear Your class" })).toBeNull();
  expect(screen.queryByText("Leads to 5 options")).toBeNull();
  expect(pathRead.mock.calls[1][0]).toMatchObject({
    key: pool.key,
    read: {
      kind: "path_context",
      subject: pool,
      edit: { input: "class", operation: "set", value: "wizard" },
    },
  });
  wait.resolve(poolView("wizard"));
  expect(await screen.findByRole("link", { name: restricted })).toBeVisible();
  expect(screen.getByText("Leads to 5 options")).toBeVisible();
  expect(screen.getByRole("combobox", { name: "Your class" })).toHaveFocus();
  expect(router.state.location.state.__TSR_index).toBe(1);
  const edited = router.state.location.href;
  router.history.back();
  expect(await screen.findByRole("link", { name: broad })).toBeVisible();
  expect(router.state.location.href).toBe(original);
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Your class" })).toHaveFocus(),
  );
  router.history.forward();
  expect(await screen.findByRole("link", { name: restricted })).toBeVisible();
  expect(router.state.location.href).toBe(edited);
  expect(pathRead).toHaveBeenCalledTimes(2);
  fireEvent.click(screen.getByRole("button", { name: "Clear Your class" }));
  expect(await screen.findByRole("link", { name: broad })).toBeVisible();
  expect(pathRead.mock.calls[2][0]).toMatchObject({
    visit_scope: "wizard",
    read: { subject: pool, edit: { input: "class", operation: "clear" } },
  });
  expect(pathRead.mock.calls[2][0].read).toHaveProperty("subject", pool);
});

it("retries a failed answer against the original scope and leaves an unreachable destination for explicit recovery", async () => {
  getProgressionSubject.mockResolvedValue(poolView());
  const response = contextRead("wizard");
  if (response.result.kind !== "path_context") throw new Error();
  response.result.context.recovery = {
    role: "decision",
    subject,
    visit_scope: "earlier",
    witness: "earlier",
    title: "Return to the earlier choice",
  };
  pathRead
    .mockResolvedValueOnce(contextRead())
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce(response);
  const router = setup(undefined, pool);
  await chooseClass("Wizard");
  const retry = await screen.findByRole("button", { name: "Retry" });
  expect(screen.getByRole("link", { name: broad })).toBeVisible();
  fireEvent.click(retry);
  const link = await screen.findByRole("link", {
    name: "Return to the earlier choice",
  });
  expect(pathRead.mock.calls[1][0]).toEqual(pathRead.mock.calls[2][0]);
  expect(link).toHaveAttribute(
    "href",
    expect.stringMatching(/choice=.+&scope=.+&view=list/),
  );
  expect(router.history.canGoBack()).toBe(false);
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(
    screen.queryByRole("link", { name: "Return to the earlier choice" }),
  ).toBeNull();
  expect(getProgressionSubject).toHaveBeenCalledTimes(1);
});

it("ignores a late superseded answer and never publishes its stale scope", async () => {
  const late = pendingSubject();
  pathRead
    .mockResolvedValueOnce(contextRead())
    .mockReturnValueOnce(late.promise)
    .mockResolvedValueOnce(contextRead("fighter"));
  getProgressionSubject.mockImplementation(async ({ visit_scope }) =>
    poolView(visit_scope),
  );
  const router = setup(undefined, pool);
  await chooseClass("Wizard");
  await chooseClass("Fighter");
  expect(await screen.findByRole("link", { name: restricted })).toBeVisible();
  late.resolve(contextRead("wizard"));
  await late.promise;
  expect(
    getProgressionSubject.mock.calls.map(([request]) => request.visit_scope),
  ).toEqual([undefined, "fighter"]);
  expect(router.state.location.state.__TSR_index).toBe(1);
});

it("reselecting the current answer cancels a pending change to the same field", async () => {
  const late = pendingSubject();
  pathRead
    .mockResolvedValueOnce(contextRead())
    .mockResolvedValueOnce(contextRead("wizard"))
    .mockReturnValueOnce(late.promise);
  getProgressionSubject.mockImplementation(async ({ visit_scope }) =>
    poolView(visit_scope),
  );
  const router = setup(undefined, pool);
  await chooseClass("Wizard");
  await screen.findByRole("link", { name: restricted });
  const href = router.state.location.href;
  await chooseClass("Fighter");
  const path = screen.getByRole("group", { name: "Current path" });
  expect(path).toHaveTextContent("Fighter…");
  await chooseClass("Wizard");
  expect(path).not.toHaveTextContent("Fighter…");
  late.resolve(contextRead("fighter", "wizard"));
  await late.promise;
  expect(
    getProgressionSubject.mock.calls.map(([request]) => request.visit_scope),
  ).toEqual([undefined, "wizard"]);
  expect(router.state.location.href).toBe(href);
});

it("names off-page selections and serializes access changes against the last successful response", async () => {
  const first = contextRead();
  const second = contextRead("both");
  const last = contextRead("elf", "both");
  const human = { title: "Human", key: "human" };
  const elf = { title: "Elf", key: "elf" };
  for (const [view, selected] of [
    [first, [human]],
    [second, [human, elf]],
    [last, [elf]],
  ] as const) {
    if (view.result.kind !== "path_context") throw new Error();
    view.result.context.label = selected.map(({ title }) => title).join(" · ");
    view.result.context.controls = [
      {
        key: "access",
        label: "Ancestry feat access",
        multiple: true,
        selected: [...selected],
        options: [elf],
        placeholder: "Any ancestry",
      },
    ];
  }
  const wait = pendingSubject();
  pathRead
    .mockResolvedValueOnce(first)
    .mockReturnValueOnce(wait.promise)
    .mockResolvedValueOnce(last);
  getProgressionSubject.mockImplementation(async ({ visit_scope }) =>
    poolView(visit_scope),
  );
  setup(undefined, pool);
  const field = await screen.findByRole("combobox", { name: "Ancestry feat access" });
  const remove = screen.getByRole("button", { name: "Remove Human" });
  fireEvent.mouseDown(field);
  fireEvent.click(
    await screen.findByText("Elf", { selector: ".ant-select-item-option-content" }),
  );
  expect(remove).toBeDisabled();
  fireEvent.click(remove);
  expect(pathRead).toHaveBeenCalledTimes(2);
  expect(pathRead.mock.calls[1][0].read).toMatchObject({
    edit: { input: "access", operation: "add", value: "elf" },
  });
  wait.resolve(second);
  expect(await screen.findByRole("button", { name: "Remove Elf" })).toBeEnabled();
  expect(screen.queryByText("Human · Elf")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Remove Human" }));
  await waitFor(() =>
    expect(screen.queryByRole("button", { name: "Remove Human" })).toBeNull(),
  );
  expect(pathRead.mock.calls[2][0]).toMatchObject({
    visit_scope: "both",
    read: { edit: { input: "access", operation: "remove", value: "human" } },
  });
  expect(screen.getByRole("button", { name: "Remove Elf" })).toBeVisible();
});

it("blocks additions at the selection limit while selected tags remain removable", async () => {
  const first = contextRead();
  const second = contextRead("one");
  const amulet = { title: "Amulet", key: "amulet" };
  const mirror = { title: "Mirror", key: "mirror" };
  const wand = { title: "Wand", key: "wand" };
  for (const [view, selected] of [
    [first, [amulet, mirror]],
    [second, [mirror]],
  ] as const) {
    if (view.result.kind !== "path_context") throw new Error();
    view.result.context.controls = [
      {
        key: "implements",
        label: "Earlier implements",
        multiple: true,
        max_selections: 2,
        selected: [...selected],
        options: [mirror, wand],
        placeholder: "Choose earlier implements",
      },
    ];
  }
  pathRead.mockResolvedValueOnce(first).mockResolvedValueOnce(second);
  getProgressionSubject.mockImplementation(async ({ visit_scope }) =>
    poolView(visit_scope),
  );
  setup(undefined, pool);
  const input = () => screen.getByRole("combobox", { name: "Earlier implements" });
  const remove = await screen.findByRole("button", { name: "Remove Amulet" });
  fireEvent.mouseDown(input());
  const option = await screen.findByRole("option", { name: "Wand" });
  expect(option).toHaveAttribute("aria-disabled", "true");
  fireEvent.click(option);
  expect(pathRead).toHaveBeenCalledTimes(1);
  expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
  fireEvent.keyDown(input(), { key: "Escape", which: 27 });
  fireEvent.click(remove);
  await waitFor(() => expect(remove).not.toBeInTheDocument());
  expect(pathRead.mock.calls[1][0].read).toMatchObject({
    edit: { input: "implements", operation: "remove", value: "amulet" },
  });
  fireEvent.mouseDown(input());
  expect(await screen.findByRole("option", { name: "Wand" })).toHaveAttribute(
    "aria-disabled",
    "false",
  );
});

it("explains an exhausted choice once and keeps the prior answers editable", async () => {
  const view = contextRead();
  const choices = poolView();
  if (view.result.kind !== "path_context" || choices.result.kind !== "choice_overview")
    throw new Error();
  choices.result.options = { entries: [] };
  const selected = [{ title: "Enigma", key: "enigma" }];
  const reason = "You already have all available muses.";
  view.result.context = {
    target: pool,
    option_count: 0,
    empty_reason: reason,
    controls: [
      {
        key: "muses",
        label: "Muses you already have",
        multiple: true,
        selected,
        options: selected,
        placeholder: "All muses",
      },
    ],
  };
  pathRead.mockResolvedValueOnce(view);
  getProgressionSubject.mockResolvedValueOnce(choices);
  setup(undefined, pool);
  const path = within(await screen.findByRole("group", { name: "Current path" }));
  expect(path.getByRole("status")).toHaveTextContent(reason);
  expect(screen.getAllByText(reason)).toHaveLength(1);
  expect(path.queryByText(/Leads to/)).toBeNull();
  expect(path.getByRole("button", { name: "Remove Enigma" })).toBeEnabled();
});

it("rejects answers and picker pages for another target, input, query, offset or generation", async () => {
  const client = new QueryClient();
  const target = { ...pool, visit_scope: "one" };
  const view = contextRead("one", "one");
  if (view.result.kind !== "path_context" || !view.result.context.controls)
    throw new Error();
  pathRead
    .mockResolvedValueOnce(contextRead("two", "one"))
    .mockResolvedValueOnce(contextRead("one", "two"))
    .mockResolvedValueOnce({ ...view, artifact_generation: "later" });
  for (let i = 0; i < 3; i++)
    await expect(
      client.fetchQuery(progressionContextQuery(target, generation)),
    ).rejects.toThrow();
  const read = inputOptionsQuery(
    target,
    generation,
    view.result.context.controls[0],
    "  Fi  ",
  );
  const result = {
    kind: "input_options",
    query: "Fi",
    input: "class",
    offset: 0,
    options: [values[1]],
  } as const;
  for (const change of [
    { query: "Wi" },
    { input: "access" },
    { offset: 2 },
    { next_offset: 4 },
  ]) {
    pathRead.mockResolvedValueOnce({
      ...view,
      result: { ...result, ...change, options: [...result.options] },
    });
    await expect(client.fetchInfiniteQuery(read)).rejects.toThrow(
      "Invalid progression response",
    );
  }
  expect(pathRead.mock.calls[3][0]).toMatchObject({
    visit_scope: "one",
    key: pool.key,
    read: {
      kind: "input_options",
      query: "Fi",
      offset: 0,
      input: "class",
      subject: pool,
    },
  });
});

it("keeps the common link separate from two level groups and marks the traced member", async () => {
  const view = poolView();
  if (view.result.kind !== "choice_overview" || !view.result.options) throw new Error();
  const member = view.result.options.entries[0];
  view.result.options.entries.push({
    ...member,
    title: "Higher feat",
    navigation: rootNavigation("feats:higher"),
    id: "other",
    level: 9,
  });
  getProgressionSubject.mockResolvedValue(view);
  const path = contextRead();
  if (path.result.kind !== "path_context") throw new Error();
  path.result.context.traced_member = "feats:higher";
  path.result.context.pools = [
    {
      role: "pool",
      witness: "offered",
      section: "direct_options",
      title: "Specific options",
      subject: { kind: "pool", key: "pool:specific" },
      visit_scope: "terms",
    },
  ];
  pathRead.mockResolvedValue(path);
  const router = setup(undefined, pool);
  const link = await screen.findByRole("link", { name: "Options" });
  expect(link).toHaveAttribute(
    "href",
    expect.stringMatching(/pool=.+&scope=.+&view=list/),
  );
  expect(
    screen.getByRole("link", { name: "Higher feat" }).closest("li"),
  ).toHaveAttribute("aria-current", "true");
  fireEvent.mouseDown(screen.getByRole("combobox", { name: "Option level" }));
  fireEvent.click(await screen.findByRole("option", { name: "Level 9" }));
  await waitFor(() => expect(screen.queryByRole("link", { name: broad })).toBeNull());
  expect(screen.getByRole("link", { name: "Higher feat" })).toBeVisible();
  expect(router.history.canGoBack()).toBe(false);
  expect(pathRead).toHaveBeenCalledTimes(1);
});

it.each([
  { kind: "pool", key: "pool:different" },
  { kind: "choice", key: pool.key },
] as const)(
  "rejects a foreign edit destination %j even with a matching outer key and scope",
  async (foreign) => {
    const response = contextRead("new", "before");
    if (response.result.kind !== "path_context") throw new Error();
    response.result.context.target = foreign;
    pathRead.mockResolvedValueOnce(response);
    const client = new QueryClient();
    await expect(
      client.fetchQuery(
        progressionContextQuery({ ...pool, visit_scope: "before" }, generation, {
          input: "class",
          operation: "set",
          value: "wizard",
        }),
      ),
    ).rejects.toThrow("Invalid progression response");
  },
);

it("keeps earlier memberships on a failed continuation, then completes the exact scoped page and count", async () => {
  const target = mockScopedRecord();
  const wait = pendingSubject();
  pathRead
    .mockImplementationOnce(membershipContextPage)
    .mockReturnValueOnce(wait.promise)
    .mockImplementation(membershipContextPage);
  setup("member:Torag", target);
  const region = await screen.findByRole("region", { name: "Belongs to" });
  const heading = within(region).getByRole("heading", { name: "Belongs to" });
  await waitFor(() => expect(pathRead).toHaveBeenCalledTimes(2));
  expect(within(region).getAllByRole("link")).toHaveLength(12);
  expect(heading).not.toHaveAttribute("aria-description");
  const request = pathRead.mock.calls[1][0];
  expect(request).toMatchObject({
    key: target.record_key,
    artifact_generation: generation,
    visit_scope: "member:Torag",
    read: { kind: "path_context", subject: target, membership_offset: 12 },
  });
  const wrong = await membershipContextPage(request);
  if (wrong.result.kind !== "path_context") throw new Error();
  wrong.result.context.membership_offset = 0;
  wait.resolve(wrong);
  const retry = await within(region).findByRole("button", { name: "Retry" });
  expect(within(region).getAllByRole("link")).toHaveLength(12);
  expect(heading).not.toHaveAttribute("aria-description");
  fireEvent.click(retry);
  expect(
    await within(region).findByRole("link", { name: "Collection 25" }),
  ).toBeVisible();
  expect(within(region).getAllByRole("link")).toHaveLength(25);
  expect(heading).toHaveAttribute("aria-description", "25");
  expect(pathRead.mock.calls[2][0]).toEqual(request);
  expect(pathRead.mock.calls[3][0]).toEqual({
    ...request,
    read: { ...request.read, membership_offset: 24 },
  });
});

it("rejects an inconsistent reverse membership continuation before appending or following it", async () => {
  const target = { kind: "record", record_key: "feats:one" } as const;
  const client = new QueryClient();
  for (const bad of [
    { next_membership_offset: 12 },
    { next_membership_offset: 25 },
    { memberships: [], next_membership_offset: undefined },
    { visit_scope: "other" },
    { target: { kind: "record", record_key: "feats:other" } as const },
  ]) {
    const view = await membershipContextPage({
      key: target.record_key,
      artifact_generation: generation,
      read: { kind: "path_context", subject: target, membership_offset: 12 },
    });
    if (view.result.kind !== "path_context") throw new Error();
    Object.assign(view.result.context, bad);
    pathRead.mockResolvedValueOnce(view);
    await expect(
      client.fetchQuery(membershipPageQuery(target, generation, 12)),
    ).rejects.toThrow("Invalid progression response");
  }
});

it.each([
  ["Shadowcaster", 14],
  ["Shadowdancer", 12],
] as const)(
  "groups and filters Shadow Illusion by its offer in %s, preserving printed level 12",
  async (provider, offered) => {
    const subject = { kind: "pool", key: "pool:" + provider } as const;
    const response = poolView();
    if (response.result.kind !== "choice_overview" || !response.result.options)
      throw new Error();
    response.key = subject.key;
    response.result.node = { subject, label: provider + " feats" };
    const entry = response.result.options.entries[0];
    const target = "feats:shadow-illusion";
    response.result.options.entries.push({
      ...entry,
      id: target,
      title: "Shadow Illusion",
      level: 12,
      navigation: rootNavigation(target),
      routes: [
        {
          kind: "offer",
          id: provider,
          label: "Archetype feat",
          provider,
          target,
          route_level: { kind: "offered", level: offered },
          printed_level: 12,
          mechanism: { kind: "archetype_feat", skill_feat: false },
        },
      ],
    });
    getProgressionSubject.mockResolvedValue(response);
    setup(undefined, subject);
    const group = await screen.findByRole("list", { name: "Level " + offered });
    const feat = within(group).getByRole("link", { name: "Shadow Illusion" });
    expect(feat).toBeVisible();
    if (offered !== 12) {
      expect(group).toHaveTextContent("Offered level 14");
      expect(group).toHaveTextContent("Printed level 12");
      expect(screen.queryByRole("list", { name: "Level 12" })).toBeNull();
    } else {
      expect(group).toHaveTextContent("Level 12");
      expect(group).not.toHaveTextContent("Printed level");
    }
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Option level" }));
    fireEvent.click(await screen.findByRole("option", { name: "Level " + offered }));
    await waitFor(() => expect(screen.queryByRole("link", { name: broad })).toBeNull());
    expect(screen.getByRole("link", { name: "Shadow Illusion" })).toBeVisible();
  },
);
