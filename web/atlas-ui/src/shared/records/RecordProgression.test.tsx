import { renderWithAtlas as render } from "../../test/render";
import {
  loadProgression,
  progressionAccessQuery,
  recordProgressionRoot,
} from "./recordExploreQueries";
import { useContext } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { createAtlasRouter } from "../../app/router";
import type {
  ProgressionAccessOccurrenceView,
  ProgressionOverviewView,
  ProgressionEntryView,
  ProgressionRequest,
  ProgressionRequirementView,
  ProgressionView,
  RecordNavigationView,
} from "../../generated/atlas";
import { RouterTestContext } from "../../test/router";
import { deferred } from "../../test/deferred";
import { emptyPathContext } from "../../test/progression";
import { detailFixture } from "../../test/fixtures";
import { ContentFields } from "./ContentFields";
import ProgressionGraph from "./ProgressionGraph";
import { ProgressionRecordFacts } from "./ProgressionRecordFacts";
import { recordDetailQueryOptions } from "./recordDetailQuery";
import { EmbeddedProgression } from "./EmbeddedProgression";
import { RecordReadingWorkspace } from "./RecordReadingWorkspace";
import { OpenRecordProgression } from "./recordExploreLocation";
import { rootNavigation } from "./useReferenceReading";
import * as graphCards from "./progressionGraphCards";
import {
  readGraphOrientation,
  rememberGraphOrientation,
} from "./progressionGraphOrientation";
import type { ComponentProps } from "react";
import type { ProgressionGraphCanvas } from "./ProgressionGraphCanvas";

// jsdom has no SVG layout. Give the real arranger positive card measurements.
vi.mock("./progressionGraphCards", async (original) => ({
  ...(await original<typeof import("./progressionGraphCards")>()),
  measureProgressionCards: async ({
    items,
  }: import("./progressionGraphDisplay").DisplayGraph) =>
    new Map([...items.keys()].map((id) => [id, { width: 160, height: 50 }])),
}));

// The reader interaction tests do not need X6's browser-only SVG canvas.
vi.mock("./ProgressionGraphCanvas", () => ({
  ignorePointerFocusForTooltip: () => {},
  restoreGraphCardFocus: (button: HTMLElement) => button.focus(),
  ProgressionGraphCanvas: ({
    orientation,
    layoutControl,
    toolbar,
  }: ComponentProps<typeof ProgressionGraphCanvas>) => (
    <>
      <div data-testid="painted-graph" data-orientation={orientation} />
      {layoutControl}
      {toolbar}
    </>
  ),
}));

const pathRead = vi.hoisted(() =>
  vi.fn<typeof import("../../api/atlasApi").getProgressionSubject>(),
);
const getProgression = vi.hoisted(() => vi.fn());
const getRelatedRecords = vi.hoisted(() => vi.fn());
const getRecordDetail = vi.hoisted(() => vi.fn());
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getProgressionSubject: pathRead,
  getProgression: (request: ProgressionRequest, signal: AbortSignal) => {
    if (request.read.kind === "graph" && request.list_page)
      return Promise.resolve(
        response(request, {
          ...request.read,
          subject: { kind: "record", record_key: request.record_key },
          page: { links: [], dependents: [] },
        }),
      );
    return getProgression(request, signal);
  },
  getRelatedRecords,
  getRecordDetail,
}));

const speaker = rootNavigation("feats:SpeakerDefense01");
const heritage = rootNavigation("heritages:BuddingSpeaker01");
const training = rootNavigation("feats:SpeakerTraining1");
const ancestryFeat = rootNavigation("feats:ElvenInstincts01");
const aiuvarin = rootNavigation("heritages:AiuvarinHeritage");
const authoredField = "/system/prerequisites/value/0/value";
const buddingSpeaker = {
  body: { kind: "record", qualification: "plain", record_key: heritage.record_key },
  path: "/0/0",
  label: "Budding Speaker",
  navigation: heritage,
} satisfies ProgressionRequirementView;
const speakerTraining = {
  body: { kind: "record", qualification: "plain", record_key: training.record_key },
  path: "/0/1",
  label: "Speaker in Training",
  navigation: training,
} satisfies ProgressionRequirementView;

const alternatives = {
  body: { kind: "any_of", children: [buddingSpeaker, speakerTraining] },
  path: "/0",
  label: "Any of",
} satisfies ProgressionRequirementView;

function response(
  request: ProgressionRequest,
  result: ProgressionView["result"],
  fields: Partial<Omit<ProgressionView, "result">> = {},
): ProgressionView {
  return {
    record: { navigation: rootNavigation(request.record_key), title: "Record" },
    artifact_generation: request.artifact_generation,
    visit_scope: request.visit_scope,
    result,
    ...fields,
  };
}

const emptyAccess = {
  access_providers: { entries: [], next_offset: null },
  ancestry_routes: { entries: [] },
};

function overview(
  request: ProgressionRequest,
  fields: Partial<ProgressionOverviewView> = {},
) {
  return response(request, {
    kind: "overview",
    ...(request.list_page ? { family: { kind: "other" as const } } : {}),
    workspace_header: { has_progression: true },
    prerequisites: [],
    required_by: { entries: [] },
    ancestry_feat_pools: [],
    access_pools: [],
    available_through: emptyAccess,
    ...fields,
  });
}

function graphRoot(
  request: ProgressionRequest,
  prerequisites: ProgressionRequirementView[] = [],
) {
  return response(request, {
    kind: "graph_root",
    workspace_header: { has_progression: true },
    prerequisites,
  });
}

function ReadAction() {
  const openProgression = useContext(OpenRecordProgression);
  return <button onClick={openProgression}>Progression</button>;
}

function setup(key: string, onReload?: () => void) {
  const router = createAtlasRouter(
    createMemoryHistory({ initialEntries: ["/records/" + key] }),
  );
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  client.setQueryData(["readiness"], {
    artifact_generation: detailFixture(key).artifact_generation,
  });
  const onReference = vi.fn();
  const detail = {
    ...detailFixture(key),
    progression: { inline_links: [], has_prerequisite_dependents: false },
  };
  return {
    router,
    onReference,
    ...render(
      <QueryClientProvider client={client}>
        <RouterTestContext router={router}>
          <RecordReadingWorkspace
            detail={detail}
            onReload={onReload}
            explore={
              <EmbeddedProgression
                detail={recordProgressionRoot(detail)}
                onReference={onReference}
                onReload={onReload}
              />
            }
          >
            <ReadAction />
          </RecordReadingWorkspace>
        </RouterTestContext>
      </QueryClientProvider>,
    ),
  };
}

beforeEach(() => {
  pathRead.mockReset().mockImplementation(emptyPathContext);
  getProgression.mockReset();
  getRecordDetail.mockReset();
  getRelatedRecords.mockReset();
  getRelatedRecords.mockImplementation(async ({ artifact_generation }) => ({
    artifact_generation,
  }));
});

describe("graph record reader", () => {
  const record = detailFixture(
    speaker.record_key,
    "Speaker’s Defense",
    heritage.record_key,
  );
  const clientForReader = () =>
    new QueryClient({ defaultOptions: { queries: { retry: false } } });
  function renderReader(client: QueryClient, navigation: RecordNavigationView) {
    const router = createAtlasRouter(
      createMemoryHistory({ initialEntries: ["/records/" + speaker.record_key] }),
    );
    const onReference = vi.fn();
    const tree = (selected: RecordNavigationView) => (
      <QueryClientProvider client={client}>
        <RouterTestContext router={router}>
          <ProgressionRecordFacts
            navigation={selected}
            generation={record.artifact_generation}
            requirements={[alternatives]}
            onReference={onReference}
          />
        </RouterTestContext>
      </QueryClientProvider>
    );
    const view = render(tree(navigation));
    return {
      onReference,
      update: (selection: RecordNavigationView) => view.rerender(tree(selection)),
    };
  }

  it("reuses exact reader fields and keeps the whole expression and references available", () => {
    const client = clientForReader();
    const full = recordDetailQueryOptions(
      speaker.record_key,
      speaker,
      record.artifact_generation,
      undefined,
      true,
    );
    client.setQueryData(full.queryKey, record);
    const { onReference } = renderReader(client, speaker);
    expect(getRecordDetail).not.toHaveBeenCalled();
    expect(screen.getByText("Any of")).toBeVisible();
    expect(screen.getByRole("link", { name: "Budding Speaker" })).toBeVisible();
    expect(screen.getByRole("link", { name: "Speaker in Training" })).toBeVisible();
    const inline = screen.getByRole("link", { name: "Nested Rule" });
    fireEvent.click(inline);
    expect(onReference.mock.calls[0].slice(0, 2)).toEqual([
      heritage.record_key,
      inline,
    ]);
  });

  it("keeps ranks and embedded selections distinct and retries a failed read independently", async () => {
    const client = clientForReader();
    const rank = { ...speaker, spell_rank: 3 };
    const embedded = {
      ...speaker,
      embedded_path: [{ collection: "items", identity: { Stable: "action" } }],
    };
    client.setQueryData(
      recordDetailQueryOptions(speaker.record_key, speaker, record.artifact_generation)
        .queryKey,
      record,
    );
    getRecordDetail
      .mockResolvedValueOnce({ ...record, selected: rank })
      .mockRejectedValueOnce(new Error("Offline"))
      .mockResolvedValueOnce({ ...record, selected: embedded });
    const { update } = renderReader(client, rank);
    await screen.findByRole("link", { name: "Nested Rule" });
    expect(getRecordDetail.mock.calls[0][0]).toMatchObject({
      record_key: rank.record_key,
      spell_rank: 3,
      expected_artifact_generation: record.artifact_generation,
    });
    update(embedded);
    expect(screen.queryByRole("link", { name: "Nested Rule" })).toBeNull();
    const retry = await screen.findByRole("button", { name: "Retry" });
    expect(getRecordDetail.mock.calls[1][0]).toMatchObject({
      record_key: embedded.record_key,
      embedded_path: embedded.embedded_path,
      expected_artifact_generation: record.artifact_generation,
    });
    expect(screen.getByText("Any of")).toBeVisible();
    fireEvent.click(retry);
    expect(await screen.findByRole("link", { name: "Nested Rule" })).toBeVisible();
    expect(getRecordDetail).toHaveBeenCalledTimes(3);
  });
});

function setupGraph(incoming: ProgressionEntryView[] = []) {
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    switch (request.read.kind) {
      case "graph_root":
        return graphRoot(request, incoming.length ? [] : [alternatives]);
      case "prerequisites":
        return response(request, { kind: "prerequisites", prerequisites: [] });
      case "required_by":
        return response(request, { kind: "required_by", page: { entries: [] } });
      case "graph":
        return response(request, {
          ...request.read,
          subject: { kind: "record", record_key: request.record_key },
          page: {
            links: [],
            dependents: [],
            record_routes: request.read.direction === "incoming" ? incoming : [],
          },
        });
      default:
        return overview(
          request,
          incoming.length ? {} : { prerequisites: [alternatives] },
        );
    }
  });
  const detail = {
    ...detailFixture(speaker.record_key, "Speaker’s Defense"),
    progression: { inline_links: [], has_prerequisite_dependents: false },
  };
  getRecordDetail.mockResolvedValue(detail);
  const path = "/records/" + speaker.record_key;
  const graphPath = path + "?record_view=explore&record_tab=progression";
  const router = createAtlasRouter(
    createMemoryHistory({ initialEntries: [graphPath] }),
  );
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <RouterTestContext router={router}>
        <ProgressionGraph
          detail={recordProgressionRoot(detail)}
          visit="graph"
          surface={{ current: null }}
          getScroller={() => null}
          onList={() => {}}
          onFollow={() => {}}
        />
      </RouterTestContext>
    </QueryClientProvider>,
  );

  return { router, path, graphPath };
}

it("opens a record drawer from the graph even without an inherited reference handler", async () => {
  const { router, path, graphPath } = setupGraph();
  const link = await screen.findByRole("link", { name: "Read record" });
  expect(link).toHaveAttribute("href", path);
  fireEvent.click(link);
  expect(
    await screen.findByRole("dialog", { name: "Speaker’s Defense" }),
  ).toBeVisible();
  expect(router.latestLocation.href).toBe(graphPath);
});

it("opens an access-only graph and inspects the route level separately from the printed level", async () => {
  setupGraph([
    {
      navigation: heritage,
      title: "Budding Speaker",
      requirements: [],
      witnesses: [],
      routes: [
        {
          id: "offering",
          kind: "offer",
          label: "Archetype feat",
          provider: heritage.record_key,
          target: speaker.record_key,
          route_level: { kind: "offered", level: 4 },
          mechanism: { kind: "archetype_feat", skill_feat: false },
          printed_level: 2,
        },
      ],
    },
  ]);
  expect(await screen.findByTestId("painted-graph")).toBeVisible();
  expect(
    screen.queryByRole("region", { name: "Available through" }),
  ).not.toBeInTheDocument();
  fireEvent.click(await screen.findByRole("button", { name: "Inspect connections" }));
  fireEvent.click(
    await screen.findByRole("button", { name: "Details for Budding Speaker" }),
  );
  const inspector = await screen.findByRole("complementary", {
    name: "Selected graph connection",
  });
  expect(within(inspector).getByText("Offers at level 4")).toBeVisible();
  expect(within(inspector).getByText("Printed level 2")).toBeVisible();
  expect(
    within(inspector).queryByRole("link", { name: "Read rule" }),
  ).not.toBeInTheDocument();
});

it("shows the grant timing, printed target level and choice in graph Details", async () => {
  setupGraph([
    {
      navigation: heritage,
      title: "Champion",
      requirements: [],
      witnesses: [],
      routes: [
        {
          id: "slot",
          kind: "grant",
          label: "Scheduled grant",
          provider: heritage.record_key,
          target: speaker.record_key,
          mechanism: { kind: "scheduled_grant" },
          route_level: { kind: "granted", level: 11 },
          printed_level: 3,
          notes: ["Selected for you — forest"],
        },
      ],
    },
  ]);
  expect(
    screen.queryByRole("region", { name: "Available through" }),
  ).not.toBeInTheDocument();
  fireEvent.click(await screen.findByRole("button", { name: "Inspect connections" }));
  fireEvent.click(await screen.findByRole("button", { name: "Details for Champion" }));
  const inspector = await screen.findByRole("complementary", {
    name: "Selected graph connection",
  });
  for (const fact of [
    "Grants at level 11",
    "Printed level 3",
    "Selected for you — forest",
  ])
    expect(within(inspector).getByText(fact)).toBeVisible();
});

describe("graph layout recovery", () => {
  const originalMeasure = graphCards.measureProgressionCards;

  beforeEach(() => localStorage.removeItem("atlas.progression.graphOrientation"));
  afterEach(() => {
    vi.restoreAllMocks();
    localStorage.removeItem("atlas.progression.graphOrientation");
  });

  it("keeps the painted graph during a slow switch and cancels back to its orientation", async () => {
    setupGraph();
    const painted = await screen.findByTestId("painted-graph");
    const horizontal = screen.getByRole("radio", { name: "Left to right" });
    const vertical = screen.getByRole("radio", { name: "Top down" });
    const feedback = within(screen.getByRole("status"));
    const pending = deferred<void>();
    vi.spyOn(graphCards, "measureProgressionCards").mockImplementationOnce(
      async (...args) => {
        await pending.promise;
        return originalMeasure(...args);
      },
    );

    fireEvent.click(vertical);
    expect(vertical).toBeChecked();
    expect(feedback.queryByText("Switching layout…")).not.toBeInTheDocument();
    expect(await feedback.findByText("Switching layout…")).toBeVisible();
    expect(painted).toHaveAttribute("data-orientation", "left-to-right");
    expect(screen.getByRole("link", { name: "Read record" })).toBeVisible();
    expect(readGraphOrientation()).toBe("left-to-right");

    fireEvent.click(horizontal);
    await act(async () => pending.resolve());
    expect(horizontal).toBeChecked();
    expect(painted).toHaveAttribute("data-orientation", "left-to-right");
    expect(feedback.queryByText("Switching layout…")).not.toBeInTheDocument();
    expect(readGraphOrientation()).toBe("left-to-right");
    fireEvent.click(vertical);
    await waitFor(() =>
      expect(painted).toHaveAttribute("data-orientation", "top-down"),
    );
    expect(readGraphOrientation()).toBe("top-down");
  });

  it("returns to the committed choice after an unsuccessful switch and can retry", async () => {
    setupGraph();
    const painted = await screen.findByTestId("painted-graph");
    vi.spyOn(graphCards, "measureProgressionCards").mockRejectedValueOnce(
      new Error("Measurement unavailable"),
    );
    fireEvent.click(screen.getByRole("radio", { name: "Top down" }));
    const retry = await screen.findByRole("button", { name: "Retry layout" });
    expect(screen.getByRole("radio", { name: "Left to right" })).toBeChecked();
    expect(painted).toHaveAttribute("data-orientation", "left-to-right");
    expect(readGraphOrientation()).toBe("left-to-right");

    retry.focus();
    fireEvent.click(retry);
    await waitFor(() =>
      expect(painted).toHaveAttribute("data-orientation", "top-down"),
    );
    expect(screen.getByRole("radio", { name: "Top down" })).toHaveFocus();
    expect(
      screen.queryByRole("button", { name: "Retry layout" }),
    ).not.toBeInTheDocument();
    expect(readGraphOrientation()).toBe("top-down");
  });

  it("offers both orientations when the first layout fails", async () => {
    rememberGraphOrientation("top-down");
    vi.spyOn(graphCards, "measureProgressionCards").mockRejectedValueOnce(
      new Error("Measurement unavailable"),
    );
    setupGraph();

    const horizontal = await screen.findByRole("radio", { name: "Left to right" });
    expect(screen.getByRole("radio", { name: "Top down" })).toBeChecked();
    expect(screen.getByRole("button", { name: /^Retry$/ })).toBeVisible();
    expect(screen.getByRole("button", { name: "Show list" })).toBeVisible();
    expect(readGraphOrientation()).toBe("top-down");

    fireEvent.click(horizontal);
    expect(await screen.findByTestId("painted-graph")).toHaveAttribute(
      "data-orientation",
      "left-to-right",
    );
    expect(readGraphOrientation()).toBe("left-to-right");
  });
});

it("keeps the mounted List while a cold Graph layout is prepared", async () => {
  const originalMeasure = graphCards.measureProgressionCards;
  const pending = deferred<void>();
  const measure = vi
    .spyOn(graphCards, "measureProgressionCards")
    .mockImplementationOnce(async (...args) => {
      await pending.promise;
      return originalMeasure(...args);
    });
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    switch (request.read.kind) {
      case "overview":
        return overview(request, { prerequisites: [alternatives] });
      case "graph_root":
        return graphRoot(request, [alternatives]);
      case "prerequisites":
        return response(request, { kind: "prerequisites", prerequisites: [] });
      case "graph":
        return response(request, {
          ...request.read,
          subject: { kind: "record", record_key: request.record_key },
          page: { links: [], dependents: [] },
        });
      default:
        return response(request, { kind: "required_by", page: { entries: [] } });
    }
  });

  try {
    setup(speaker.record_key);
    fireEvent.click(screen.getByRole("button", { name: "Progression" }));
    const item = await screen.findByRole("link", { name: "Budding Speaker" });
    const graph = screen.getByRole("radio", { name: "Graph" });
    fireEvent.click(graph);
    expect(graph).not.toBeChecked();
    expect(item).toBeVisible();
    expect(
      await screen.findByRole("status", { name: "Loading progression graph…" }),
    ).toBeVisible();
    expect(getProgression).toHaveBeenCalledWith(
      expect.objectContaining({
        read: { kind: "graph_root" },
      }),
      expect.anything(),
    );
    expect(screen.getByRole("link", { name: "Budding Speaker" })).toBe(item);
    expect(screen.queryByTestId("painted-graph")).not.toBeInTheDocument();

    await act(async () => pending.resolve());
    expect(await screen.findByTestId("painted-graph")).toBeVisible();
    expect(item).not.toBeInTheDocument();
    expect(
      getProgression.mock.calls.filter(([request]) => request.read.kind === "overview"),
    ).toHaveLength(1);
    expect(
      getProgression.mock.calls.filter(
        ([request]) => request.read.kind === "graph_root",
      ),
    ).toHaveLength(1);
  } finally {
    pending.resolve();
    measure.mockRestore();
  }
});

it("uses the supplied name casing and restores the written text when links change", () => {
  const onReference = vi.fn();
  const view = (label?: string) => (
    <ContentFields
      fields={[
        {
          locator: {
            record: speaker.record_key,
            field: authoredField,
            embedded_path: [],
          },
          role: "prerequisite",
          source_fingerprint: null,
          body: {
            kind: "html",
            html: "<strong>budding speaker</strong> heritage or Speaker in Training",
            controls: [],
            inclusions: [],
          },
        },
      ]}
      progressionLinks={[
        { field: authoredField, text: "budding speaker", label, navigation: heritage },
      ]}
      onReference={onReference}
    />
  );
  const { rerender } = render(view("Budding Speaker"));
  expect(screen.getByText("Prerequisites").parentElement).toHaveTextContent(
    "Budding Speaker heritage or Speaker in Training",
  );
  const link = screen.getByRole("link", { name: "Budding Speaker" });
  expect(link).toHaveAttribute("href", expect.stringContaining(heritage.record_key));
  expect(
    screen.queryByRole("link", { name: "Speaker in Training" }),
  ).not.toBeInTheDocument();
  fireEvent.click(link);
  expect(onReference).toHaveBeenCalledWith(heritage.record_key, link, heritage);
  rerender(view());
  expect(screen.getByRole("link", { name: "budding speaker" })).toBeVisible();
  expect(screen.getByText("Prerequisites").parentElement).toHaveTextContent(
    "budding speaker heritage or Speaker in Training",
  );
});

it("reads a grouped reverse alternative in prose and preserves the progression history", async () => {
  const grouped = [
    {
      path: "/requirements",
      label: "All of",
      body: {
        kind: "all_of",
        children: [
          alternatives,
          {
            body: {
              kind: "proficiency",
              minimum: "trained",
              rank_label: "Trained",
              subject: { kind: "skill", name: "Medicine" },
            },
            path: "/medicine",
            label: "Trained in Medicine",
          },
        ],
      },
    },
  ] satisfies ProgressionRequirementView[];
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    request.record_key === heritage.record_key
      ? overview(request, {
          required_by: {
            entries: [
              {
                title: "Speaker’s Defense",
                navigation: speaker,
                level: 5,
                requirements: grouped,
                witnesses: [{ path: "/0/0", alternative: true }],
              },
            ],
          },
        })
      : overview(request, { prerequisites: [alternatives] }),
  );
  const { router, onReference } = setup(heritage.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  expect(await screen.findByText("Required by")).toBeVisible();
  expect(screen.getByText("Alternative prerequisite")).toBeVisible();
  expect(screen.getByText("Level 5")).toBeVisible();
  expect(router.latestLocation.search.record_tab).toBe("progression");
  expect(
    screen.getByText("Prerequisites", { exact: true }).parentElement,
  ).toHaveTextContent(
    "Prerequisites (Budding Speaker or Speaker in Training) and Trained in Medicine",
  );
  expect(
    getProgression.mock.calls.filter(([request]) => request.read.kind === "overview"),
  ).toHaveLength(1);
  expect(screen.getByRole("link", { name: "Speaker in Training" })).toBeVisible();
  expect(
    screen.queryByRole("button", { name: "Expand Budding Speaker" }),
  ).not.toBeInTheDocument();
  const title = screen.getByRole("link", { name: "Speaker’s Defense" });
  expect(title).toHaveAttribute(
    "href",
    expect.stringContaining(
      "/characters/progression?record=" + encodeURIComponent(speaker.record_key),
    ),
  );
  fireEvent.click(title, { metaKey: true });
  expect(onReference).not.toHaveBeenCalled();
  const read = screen.getByRole("link", { name: "Read Speaker’s Defense" });
  expect(read).toHaveAttribute("href", "/records/" + speaker.record_key);
  fireEvent.click(read);
  expect(onReference).toHaveBeenCalledWith(
    speaker.record_key,
    read,
    speaker,
    undefined,
    expect.objectContaining({ kind: "progression-list" }),
  );
  expect(router.latestLocation.pathname).toBe("/records/" + heritage.record_key);
  await act(async () => router.history.back());
  expect(screen.getByRole("button", { name: "Progression" })).toBeVisible();
  await act(async () => router.history.forward());
  expect(await screen.findByText("Required by")).toBeVisible();
  expect(
    screen.getByText("Prerequisites", { exact: true }).parentElement,
  ).toHaveTextContent(
    "Prerequisites (Budding Speaker or Speaker in Training) and Trained in Medicine",
  );
});

it("shows a terminal match’s additional conditions without loading the branch", async () => {
  const mandatory = [
    {
      path: "/requirements",
      label: "All of",
      body: {
        kind: "all_of",
        children: [
          buddingSpeaker,
          {
            body: { kind: "unavailable" },
            path: "/other",
            label: "can't have a patron deity",
          },
        ],
      },
    },
  ] satisfies ProgressionRequirementView[];
  const reload = vi.fn();
  const continuation = deferred<void>();
  const stalledBranch = new Promise<ProgressionView>(() => {});
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    request.read.kind === "required_by"
      ? continuation.promise.then(() =>
          response(
            request,
            { kind: "required_by", page: { entries: [] } },
            { artifact_generation: "changed" },
          ),
        )
      : request.record_key === heritage.record_key
        ? overview(request, {
            required_by: {
              next_offset: 72,
              entries: [
                {
                  title: "Dependent feat",
                  navigation: speaker,
                  requirements: mandatory,
                  witnesses: [{ path: buddingSpeaker.path, alternative: false }],
                  condensable_match: buddingSpeaker.path,
                },
              ],
            },
          })
        : stalledBranch,
  );
  setup(heritage.record_key, reload);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  expect(await screen.findByText("can't have a patron deity")).toBeVisible();
  expect(
    getProgression.mock.calls.filter(([request]) => request.read.kind === "overview"),
  ).toHaveLength(1);
  expect(
    screen.queryByRole("link", { name: "Budding Speaker" }),
  ).not.toBeInTheDocument();
  expect(screen.queryByText("All of")).not.toBeInTheDocument();

  await waitFor(() =>
    expect(
      getProgression.mock.calls.some(
        ([request]) => request.read.kind === "required_by",
      ),
    ).toBe(true),
  );
  continuation.resolve();
  fireEvent.click(await screen.findByRole("button", { name: "Reload record" }));
  expect(reload).toHaveBeenCalledOnce();
  expect(screen.queryByText("can't have a patron deity")).not.toBeInTheDocument();
});

it("keeps access evidence modes separate through continuation and rejects mismatched coverage", async () => {
  const key = aiuvarin.record_key;
  const pool = { kind: "ancestry", trait_key: "elf" } as const;
  const access = (full: boolean) =>
    progressionAccessQuery(key, "generation", pool, full);
  expect(access(true).queryKey).not.toEqual(access(false).queryKey);
  const client = new QueryClient();
  for (const full of [false, true]) {
    const entry = {
      id: "one",
      title: "One",
      context: [],
      level: 1,
      navigation: ancestryFeat,
      routes: [],
    };
    const included = { kind: "included" as const, tree: [], witnesses: [] };
    const omitted = { kind: "omitted" } as const;
    getProgression.mockImplementation(async (request: ProgressionRequest) => {
      if (request.read.kind !== "pool") throw Error("wrong read");
      const { offset, include_entry_requirements } = request.read;
      expect(Boolean(include_entry_requirements)).toBe(full);
      // Only page 2 should disagree with the requested coverage.
      const requirements = full
        ? [included, included, omitted][offset]
        : [omitted, omitted, included][offset];
      return response(request, {
        kind: "pool",
        pool,
        page: { entries: [{ ...entry, requirements }], next_offset: offset + 1 },
      });
    });
    const data = await client.fetchInfiniteQuery({ ...access(full), pages: 2 });
    expect(data.pageParams).toEqual([0, 1]);
    await expect(
      loadProgression(
        key,
        "generation",
        { kind: "pool", pool, offset: 2, include_entry_requirements: full },
        new AbortController().signal,
        true,
      ),
    ).rejects.toThrow("Invalid progression response");
  }
  client.clear();
});

it("rejects non-advancing or invalid continuations before they can join a List", async () => {
  const read = (offset: number) =>
    loadProgression(
      speaker.record_key,
      "generation",
      { kind: "required_by", offset },
      new AbortController().signal,
      true,
    );
  for (const next_offset of [-1, 0, 2, 72, 72.5, Number.MAX_SAFE_INTEGER + 1]) {
    getProgression.mockImplementationOnce(async (request: ProgressionRequest) =>
      response(request, { kind: "required_by", page: { entries: [], next_offset } }),
    );
    await expect(read(72)).rejects.toThrow("Invalid progression response");
  }
  getProgression.mockImplementationOnce(async (request: ProgressionRequest) =>
    overview(request, { required_by: { entries: [], next_offset: 0 } }),
  );
  await expect(
    loadProgression(
      speaker.record_key,
      "generation",
      { kind: "overview" },
      new AbortController().signal,
    ),
  ).rejects.toThrow("Invalid progression response");
});

it("keeps dependents through a failed continuation and resumes past an empty page on Retry", async () => {
  const reads: number[] = [];
  const entry = (title: string, navigation: RecordNavigationView) => ({
    title,
    navigation,
    requirements: [],
    witnesses: [],
  });
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    if (request.read.kind === "overview")
      return overview(request, {
        required_by: {
          entries: [entry("Earlier dependent", training)],
          next_offset: 72,
        },
      });
    if (request.read.kind !== "required_by") throw new Error("Unexpected read");
    reads.push(request.read.offset);
    if (reads.length === 1) throw new Error("Continuation failed");
    return response(request, {
      kind: "required_by",
      page:
        request.read.offset === 72
          ? { entries: [], next_offset: 144 }
          : { entries: [entry("Final dependent", ancestryFeat)] },
    });
  });
  setup(speaker.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  const retry = await screen.findByRole("button", { name: "Retry" });
  const original = screen.getByRole("link", { name: "Earlier dependent" });
  expect(original).toBeVisible();
  expect(reads).toEqual([72]);
  fireEvent.click(retry);
  expect(await screen.findByRole("link", { name: "Final dependent" })).toBeVisible();
  expect(screen.getByRole("link", { name: "Earlier dependent" })).toBe(original);
  expect(reads).toEqual([72, 72, 144]);
  expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
});

it("offers named destinations without opening any pool or guessing a reverse link", async () => {
  const choices = [
    { title: "Elf heritages", option_count: 8, key: "heritages" },
    { title: "Elf feats", option_count: 50, key: "feats" },
  ].map(({ title, option_count, key }) => ({
    subject: { kind: "pool" as const, key },
    title,
    option_count,
    role: "pool" as const,
    visit_scope: "elf-" + key,
    witness: "offer:" + key,
    step: {
      provider: aiuvarin.record_key,
      offer: "elf-" + key,
      pool: key,
      purpose: key,
    },
  }));
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    overview(request, { choices }),
  );
  setup(aiuvarin.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  const offers = await screen.findByRole("region", { name: "Choices" });
  for (const { title, option_count } of choices) {
    const link = within(offers).getByRole("link", { name: title });
    expect(link).toHaveAttribute(
      "href",
      expect.stringMatching(/pool=.+&scope=.+&view=list/),
    );
    expect(link.closest("li")).toHaveTextContent(
      "Leads to " + option_count + " options",
    );
  }
  expect(screen.queryByRole("heading", { name: "Options" })).toBeNull();
  expect(screen.queryByRole("region", { name: "Available through" })).toBeNull();
  expect(screen.queryByRole("combobox", { name: "Feat level" })).toBeNull();
  for (const [request] of getProgression.mock.calls)
    expect(request.read.kind).toBe("overview");
  for (const [request] of pathRead.mock.calls)
    expect(request.read.kind).toBe("path_context");
});

it("offers record reload when the progression response is from another generation", async () => {
  const reload = vi.fn();
  getProgression.mockImplementation(async (request: ProgressionRequest) => ({
    ...overview(request, { prerequisites: [alternatives] }),
    artifact_generation: "changed",
  }));
  setup(speaker.record_key, reload);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  fireEvent.click(await screen.findByRole("button", { name: "Reload record" }));
  expect(reload).toHaveBeenCalledOnce();
  expect(screen.queryByText("Any of")).not.toBeInTheDocument();
});

it("pages access routes independently and opens a route's record in the drawer", async () => {
  const route = (navigation: RecordNavigationView, title: string, level: number) => ({
    id: navigation.record_key,
    navigation,
    title,
    level,

    context: [],
    requirements: { kind: "omitted" } as const,
  });
  const occurrence = {
    provider: speaker.record_key,
    target: heritage.record_key,
    printed_level: 1,
  };
  const firstRoute = {
    ...route(speaker, "First route", 1),
    routes: [
      {
        ...occurrence,
        id: "choice",
        kind: "offer",
        label: "Class feat",
        route_level: { kind: "printed" },
        mechanism: { kind: "class_feat" },
        qualification: {
          prerequisite_policy: "applies",
          route_requirements: { kind: "required", requirements: [speakerTraining] },
        },
      },
      {
        ...occurrence,
        id: "grant",
        kind: "grant",
        label: "Fixed grant",
        route_level: { kind: "granted", level: 1 },
        mechanism: { kind: "fixed_grant" },
        qualification: {
          prerequisite_policy: "waived",
          route_requirements: { kind: "waived" },
          evidence: [
            {
              kind: "route_prerequisite_rule",
              location: {
                record: speaker.record_key,
                embedded_path: [],
                field: "/system/description/value",
              },
            },
          ],
        },
      },
    ] satisfies ProgressionAccessOccurrenceView[],
  };
  const continuation = deferred<void>();
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    request.read.kind === "access_providers"
      ? continuation.promise.then(() =>
          response(request, {
            kind: "access_providers",
            page: {
              entries: [
                {
                  ...route(training, "Second route", 4),
                  routes: [
                    {
                      ...occurrence,
                      provider: training.record_key,
                      id: "separate-rule",
                      kind: "grant",
                      label: "Fixed grant",
                      notes: ["Selected for you — forest"],
                      route_level: { kind: "granted", level: 4 },
                      mechanism: { kind: "fixed_grant" },
                      qualification: {
                        prerequisite_policy: "waived",
                        route_requirements: { kind: "waived" },
                        evidence: [
                          {
                            kind: "route_prerequisite_rule",
                            location: {
                              record: speaker.record_key,
                              embedded_path: [],
                              field: "/system/description/value",
                            },
                          },
                        ],
                      },
                    },
                  ],
                },
              ],
              next_offset: null,
            },
          }),
        )
      : overview(request, {
          available_through: {
            ...emptyAccess,
            access_providers: {
              entries: [firstRoute],
              next_offset: 72,
            },
          },
        }),
  );

  const { onReference, router } = setup(heritage.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  expect(
    await screen.findByRole("heading", { name: "Available through" }),
  ).toBeVisible();
  const first = screen.getByRole("link", { name: "First route" });
  expect(screen.getByText("Normal prerequisites waived")).toBeVisible();
  expect(screen.queryByRole("link", { name: /^Read rule$/ })).not.toBeInTheDocument();
  expect(screen.queryByText("No additional requirements")).not.toBeInTheDocument();

  continuation.resolve();
  expect(await screen.findByRole("link", { name: "Second route" })).toBeVisible();
  expect(screen.getByText("Granted at level 4")).toBeVisible();
  expect(screen.getByText("Selected for you — forest")).toBeVisible();
  expect(screen.getAllByText("Printed level 1")).toHaveLength(2);
  expect(screen.getByRole("link", { name: /^Read rule$/ })).toHaveAttribute(
    "href",
    expect.stringContaining(speaker.record_key),
  );
  expect(first).toBeVisible();
  expect(getProgression.mock.calls.map(([request]) => request)).toContainEqual(
    expect.objectContaining({
      record_key: heritage.record_key,
      read: { kind: "access_providers", offset: 72 },
    }),
  );

  const read = screen.getByRole("link", { name: "Read First route" });
  fireEvent.click(read);
  expect(onReference).toHaveBeenCalledWith(
    speaker.record_key,
    read,
    speaker,
    undefined,
    expect.objectContaining({ kind: "progression-list" }),
  );
  expect(router.latestLocation.pathname).toBe("/records/" + heritage.record_key);
});

it.each([
  ["required", "authored_text", "applies", true],
  ["incomplete", "unavailable", "applies", true],
  ["conditional", "authored_text", "unresolved", false],
  ["incomplete", "unavailable", "unresolved", false],
] as const)(
  "handles nested pool requirements and acquisition routes for %s with %s and policy %s",
  async (kind, fact, policy, visible) => {
    const routeRequirements = [
      {
        path: "/0",
        label: "Any of",
        body: {
          kind: "any_of",
          children: [
            {
              body: { kind: "companion", capability: "familiar" },
              path: "/0/0",
              label: "a familiar",
              subject_key: "familiar",
            },
            {
              body: { kind: fact },
              path: "/0/1",
              label:
                fact === "authored_text"
                  ? "another companion"
                  : "Reference unavailable",
            },
          ],
        },
      },
    ] satisfies ProgressionRequirementView[];
    getProgression.mockImplementation(async (request: ProgressionRequest) => {
      if (request.read.kind !== "pool") {
        return overview(request, {
          access_pools: [
            { kind: "archetype_feats", label: "Archetype feats", notes: [] },
          ],
        });
      }
      return response(request, {
        kind: "pool",
        pool: request.read.pool,
        page: {
          entries: [
            {
              id: "test",
              title: "Familiar upgrade",
              navigation: speaker,
              level: 4,

              context: [],
              requirements: { kind: "omitted" },
              routes: [
                {
                  id: "test-route",
                  kind: "offer",
                  label: "Archetype feat",
                  notes: ["Requires Medic Dedication", "Requires Medic Dedication"],
                  provider: heritage.record_key,
                  target: speaker.record_key,
                  route_level: { kind: "offered", level: 4 },
                  mechanism: {
                    kind: "archetype_feat",
                    skill_feat: false,
                  },
                  printed_level: 4,
                  qualification: {
                    prerequisite_policy: policy,
                    route_requirements:
                      kind === "incomplete"
                        ? {
                            kind,
                            requirements: routeRequirements,
                            disposition:
                              policy === "applies" ? "applicable" : "conditional",
                          }
                        : { kind, requirements: routeRequirements },
                  },
                },
              ],
            },
          ],
          next_offset: null,
        },
      });
    });

    setup(heritage.record_key);
    fireEvent.click(screen.getByRole("button", { name: "Progression" }));
    expect(
      await screen.findByRole("heading", { name: "Archetype feats" }),
    ).toBeVisible();
    await screen.findByText("Familiar upgrade");
    expect(screen.getAllByText("Requires Medic Dedication")).toHaveLength(2);
    if (!visible) {
      expect(screen.queryByText("Also requires")).not.toBeInTheDocument();
      expect(screen.queryByText("Ways to get a familiar")).not.toBeInTheDocument();
      return;
    }
    expect(await screen.findByRole("link", { name: "a familiar" })).toHaveAttribute(
      "href",
      "/characters/progression?requirement=ZmFtaWxpYXI&view=list",
    );
    expect(screen.getByText("Also requires").parentElement).toHaveTextContent(
      fact === "authored_text"
        ? "a familiar or another companion"
        : "a familiar or Reference unavailable",
    );
    expect(screen.queryByText("Expert in Crafting")).not.toBeInTheDocument();
    expect(screen.queryByText(/unverified/i)).not.toBeInTheDocument();
  },
);

it("links direct prerequisites with their scope and Read without requesting children", async () => {
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    if (request.read.kind === "overview")
      return overview(request, {
        prerequisites: [
          {
            ...buddingSpeaker,
            has_prerequisites: true,
            destination: {
              subject: { kind: "record", record_key: heritage.record_key },
              role: "reference",
              title: buddingSpeaker.label,
              witness: "specific",
              visit_scope: "qualified",
            },
          },
        ],
      });
    throw new Error("Unexpected child read");
  });
  setup(speaker.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  const link = await screen.findByRole("link", { name: "Budding Speaker" });
  expect(link).toHaveAttribute(
    "href",
    expect.stringContaining("scope=" + btoa("qualified")),
  );
  expect(screen.queryByRole("button", { name: "Expand Budding Speaker" })).toBeNull();
  expect(link).toHaveAttribute(
    "href",
    expect.stringContaining(
      "/characters/progression?record=" + encodeURIComponent(heritage.record_key),
    ),
  );
  expect(screen.getByRole("link", { name: "Read Budding Speaker" })).toHaveAttribute(
    "href",
    "/records/" + heritage.record_key,
  );
  expect(
    getProgression.mock.calls
      .filter(([request]) => request.read.kind !== "graph")
      .map(([request]) => [request.record_key, request.read.kind, request.visit_scope]),
  ).toEqual([[speaker.record_key, "overview", undefined]]);
  expect(getProgression.mock.calls[0][0]).not.toHaveProperty(
    "include_prerequisite_branches",
  );
});

it("groups reverse references by the qualified subject and preserves alternatives", async () => {
  const named = {
    ...buddingSpeaker,
    label: "Selected speaker",
    subject_key: "speaker-choice",
    body: {
      kind: "casting",
      requirement: {
        kind: "named_spell",
        record_key: heritage.record_key,
        qualification: null,
      },
    },
  } satisfies ProgressionRequirementView;
  const witness = { path: named.path, alternative: false, retain_requirement: true };
  const entry = {
    title: "First dependent",
    requirements: [named],
    witnesses: [witness],
    navigation: speaker,
  };
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    overview(request, {
      required_by: {
        entries: [
          entry,
          {
            ...entry,
            title: "Other choice",
            navigation: rootNavigation("test:other"),
            requirements: [{ ...named, subject_key: "another-choice" }],
          },
          {
            ...entry,
            title: "Third dependent",
            navigation: training,
            requirements: [
              {
                ...alternatives,
                body: { kind: "any_of", children: [named, speakerTraining] },
              },
            ],
            witnesses: [{ ...witness, alternative: true }],
          },
        ],
      },
    }),
  );
  setup(heritage.record_key, vi.fn());
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  expect(await screen.findByText("Third dependent")).toBeVisible();
  expect(screen.getAllByRole("heading", { name: "Selected speaker" })).toHaveLength(2);
  expect(screen.getByText("Alternative prerequisite")).toBeVisible();
  expect(screen.getByRole("link", { name: "Speaker in Training" })).toBeVisible();
});

it("keeps option counts without expanding or loading downstream dependents", async () => {
  const entries: ProgressionEntryView[] = [
    {
      title: "Full catalog",
      navigation: training,
      level: 2,
      option_count: 5,
      has_prerequisite_dependents: true,
      requirements: [],
      witnesses: [],
    },
    {
      title: "Offered only",
      navigation: ancestryFeat,
      option_count: 1,
      requirements: [],
      witnesses: [],
    },
    {
      title: "No later choices",
      navigation: aiuvarin,
      requirements: [],
      witnesses: [],
    },
  ];
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    if (request.read.kind === "overview")
      return overview(request, { required_by: { entries } });
    throw new Error("Unexpected record read");
  });
  setup(speaker.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  const catalog = await screen.findByRole("link", { name: "Full catalog" });
  const facts = catalog.closest("li")!.querySelector(".record-progression__facts");
  expect(facts).toHaveTextContent("Level 2");
  expect(facts).toHaveTextContent("Leads to 5 options");
  expect(
    screen.getByRole("link", { name: "Offered only" }).closest("li"),
  ).toHaveTextContent("Leads to 1 option");
  expect(
    screen.queryByRole("button", { name: "Expand Offered only" }),
  ).not.toBeInTheDocument();
  expect(
    screen.getByRole("link", { name: "No later choices" }).closest("li"),
  ).not.toHaveTextContent("Leads to");
  expect(getProgression).toHaveBeenCalledTimes(1);
  expect(getProgression.mock.lastCall?.[0]).toMatchObject({
    record_key: speaker.record_key,
    read: { kind: "overview" },
  });
  expect(screen.queryByRole("button", { name: "Expand Full catalog" })).toBeNull();
});

it("shows scoped choices and facts even if no legacy providers exist", async () => {
  const choice = {
    witness: "test:decision",
    role: "decision" as const,
    subject: { kind: "choice" as const, key: "deity" },
    title: "Choose a deity",
    visit_scope: "deity:via-cleric",
    step: {
      provider: speaker.record_key,
      purpose: "deity",
      pool: "deities",
      offer: "deity:via-cleric",
    },
  };
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    overview(request, {
      choices: [
        {
          ...choice,
          option_count: 476,
          qualifications: ["Only if you do not already have a deity."],
        },
      ],
      available_through: {
        ...emptyAccess,
        choices: [
          { ...choice, visit_scope: "deity:member" },
          {
            witness: "test:provider",
            role: "provider",
            subject: { kind: "record", record_key: heritage.record_key },
            title: "Budding Speaker",
            qualifications: ["Choose one of the listed feats."],
          },
        ],
      },
      facts: [
        {
          witness: "test:fact",
          role: "fact",
          title: "Worship",
          subject: { kind: "requirement", key: "worship" },
          visit_scope: "individual",
        },
      ],
    }),
  );
  setup(speaker.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  const upstream = await screen.findByRole("region", { name: "Available through" });
  const forward = screen.getByRole("region", { name: "Choices" });
  expect(within(upstream).getByRole("link", { name: choice.title })).toHaveAttribute(
    "href",
    expect.stringMatching(/choice=.+&scope=/),
  );
  expect(upstream).not.toHaveTextContent("Leads to");
  expect(
    within(upstream).getByRole("link", { name: "Budding Speaker" }),
  ).toHaveAttribute("href", expect.stringMatching(/record=.+&view=list/));
  expect(
    within(upstream).getByRole("link", { name: "Read Budding Speaker" }),
  ).toHaveAttribute("href", "/records/" + heritage.record_key);
  expect(upstream).toHaveTextContent("Choose one of the listed feats.");
  expect(forward).toHaveTextContent("Leads to 476 options");
  expect(forward).toHaveTextContent("Only if you do not already have a deity.");
  expect(screen.getByRole("link", { name: "Worship" })).toHaveAttribute(
    "href",
    expect.stringMatching(/requirement=.+&scope=/),
  );
  expect(
    screen.queryByRole("link", { name: "Read Choose a deity" }),
  ).not.toBeInTheDocument();
});

it("keeps an embedded candidate's scope on full links, Graph reads and List return", async () => {
  const route = "v1:via-speaker";
  const pathHref = (view: "list" | "graph") =>
    `/characters/progression?record=${encodeURIComponent(training.record_key)}&scope=${btoa(route).replace(/=+$/, "")}&view=${view}`;
  const trainingOffer = {
    subject: { kind: "choice" as const, key: "training" },
    witness: "test:training",
    role: "decision" as const,
    title: "Choose training",
    visit_scope: "training-path",
    step: {
      provider: speaker.record_key,
      purpose: "training",
      offer: "speaker",
      pool: "training",
    },
  };
  pathRead.mockImplementation(async (request) => {
    const view = await emptyPathContext(request);
    if (view.result.kind === "path_context" && request.visit_scope === route) {
      view.result.context.exits = [
        {
          role: "general",
          witness: "ordinary",
          subject: { kind: "record", record_key: training.record_key },
          title: "View ordinary training",
        },
      ];
    }
    return view;
  });
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    switch (request.read.kind) {
      case "overview":
        if (request.record_key === training.record_key)
          return overview(request, {
            qualifications: [
              request.visit_scope === route ? "Through Speaker" : "Ordinary training",
            ],
            available_through: request.visit_scope
              ? { ...emptyAccess, choices: [trainingOffer] }
              : emptyAccess,
            workspace_header: {
              has_progression: true,
              selection: request.visit_scope
                ? {
                    choice: trainingOffer,
                    provider: {
                      subject: { kind: "record", record_key: speaker.record_key },
                      label: "Speaker",
                      navigation: speaker,
                    },
                  }
                : undefined,
            },
            direct_options: request.visit_scope
              ? {
                  entries: [
                    {
                      title: "Starting benefit",
                      id: "benefit",
                      navigation: ancestryFeat,
                      level: 1,
                      context: [],
                      requirements: { kind: "included", tree: [], witnesses: [] },
                      routes: [
                        {
                          kind: "offer",
                          id: "starting",
                          label: "Choice",
                          provider: speaker.record_key,
                          target: ancestryFeat.record_key,
                          mechanism: { kind: "build_choice", picks: 1 },
                        },
                      ],
                    },
                  ],
                }
              : undefined,
          });
        return overview(request, {
          choices: [trainingOffer],
          direct_options: {
            entries: [
              {
                title: "Speaker Training",
                id: "training",
                navigation: training,
                level: 1,
                option_count: 8,
                actions: [
                  {
                    witness: "training",
                    role: "decision",
                    title: "Speaker Training",
                    subject: { kind: "record", record_key: training.record_key },
                    visit_scope: route,
                    option_count: 8,
                  },
                ],
                context: [],
                requirements: {
                  kind: "included",
                  tree: [
                    {
                      ...buddingSpeaker,
                      destination: {
                        witness: "test:fact",
                        role: "fact",
                        title: buddingSpeaker.label,
                        subject: { kind: "requirement", key: "speaker" },
                        visit_scope: "speaker-path",
                      },
                    },
                  ],
                  witnesses: [],
                },
                routes: [
                  {
                    kind: "offer",
                    id: "candidate",
                    label: "Choice",
                    provider: speaker.record_key,
                    target: training.record_key,
                    mechanism: { kind: "build_choice", picks: 1 },
                  },
                ],
              },
            ],
            next_offset: null,
          },
        });
      case "graph_root":
        return graphRoot(request);
      case "graph":
        return response(request, {
          ...request.read,
          subject: { kind: "record", record_key: request.record_key },
          page: { links: [], dependents: [] },
        });
      default:
        throw new Error("Unexpected read " + request.read.kind);
    }
  });
  setup(speaker.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  const candidate = await screen.findByRole("link", { name: "Speaker Training" });
  expect(candidate.closest("li")).toHaveTextContent("Leads to 8 options");
  expect(candidate).toHaveAttribute("href", pathHref("list"));
  const direct = screen.getByRole("region", { name: "Options" });
  const decisions = screen.getByRole("region", { name: "Choices" });
  expect(
    within(direct).getByRole("link", { name: buddingSpeaker.label }),
  ).toHaveAttribute("href", expect.stringMatching(/requirement=.+&scope=/));
  expect(
    within(direct).getByRole("link", { name: "Read " + buddingSpeaker.label }),
  ).toHaveAttribute("href", "/records/" + heritage.record_key);
  expect(
    within(decisions).getByRole("link", { name: "Choose training" }),
  ).toHaveAttribute("href", expect.stringMatching(/choice=.+&scope=/));
  expect(
    within(direct).queryByRole("button", { name: "Expand Speaker Training" }),
  ).toBeNull();
  expect(getProgression.mock.calls.some(([r]) => r.read.kind === "required_by")).toBe(
    false,
  );
  fireEvent.click(candidate);
  expect(await screen.findByText("Through Speaker")).toBeVisible();
  expect(screen.getByRole("link", { name: "Starting benefit" })).toBeVisible();
  const full = () => screen.getByRole("link", { name: "Open this path in Characters" });
  expect(full()).toHaveAttribute("href", pathHref("list"));
  expect(screen.getByRole("link", { name: "View ordinary training" })).toHaveAttribute(
    "href",
    expect.not.stringContaining("scope="),
  );
  fireEvent.click(screen.getByRole("radio", { name: "Graph" }));
  expect(await screen.findByTestId("painted-graph")).toBeVisible();
  expect(screen.queryByText("Through Speaker")).toBeNull();
  expect(full()).toHaveAttribute("href", pathHref("graph"));
  const requests = getProgression.mock.calls.map(
    ([request]) => request as ProgressionRequest,
  );
  const graph = requests.filter(
    (request) => request.read.kind === "graph_root" || request.read.kind === "graph",
  );
  const trainingReads = graph.filter(
    (request) => request.record_key === training.record_key,
  );
  expect(trainingReads.map(({ read }) => read.kind)).toContain("graph_root");
  for (const request of trainingReads) expect(request.visit_scope).toBe(route);
  fireEvent.click(screen.getByRole("radio", { name: "List" }));
  expect(await screen.findByText("Through Speaker")).toBeVisible();
  expect(full()).toHaveAttribute("href", pathHref("list"));
  fireEvent.click(screen.getByRole("link", { name: "View ordinary training" }));
  expect(await screen.findByText("Ordinary training")).toBeVisible();
  expect(screen.queryByRole("link", { name: "Starting benefit" })).toBeNull();
});

it("rejects a reverse choice without its traced route and a shared member returned as a local option", async () => {
  const choices = [
    {
      witness: "test:decision",
      role: "decision" as const,
      subject: { kind: "choice" as const, key: "muse" },
      title: "Choose a muse",
      step: {
        provider: speaker.record_key,
        purpose: "muse",
        pool: "muses",
        offer: "muse:one",
      },
    },
  ];
  const read = () =>
    loadProgression(
      speaker.record_key,
      "test",
      { kind: "overview" },
      new AbortController().signal,
      true,
    );
  getProgression.mockImplementationOnce((request: ProgressionRequest) =>
    overview(request, {
      available_through: { ...emptyAccess, choices },
    }),
  );
  await expect(read()).rejects.toThrow("Invalid progression response");
  getProgression.mockImplementationOnce((request: ProgressionRequest) =>
    overview(request, {
      choices: [{ ...choices[0], visit_scope: "one" }],
      direct_options: {
        entries: [
          {
            id: "usual",
            navigation: training,
            title: "Training",
            context: [],
            requirements: { kind: "included", tree: [], witnesses: [] },
            routes: [
              {
                kind: "offer",
                id: "candidate",
                label: "Choice",
                provider: speaker.record_key,
                target: training.record_key,
                mechanism: { kind: "build_choice", choice: "muse", picks: 1 },
              },
            ],
          },
        ],
      },
    }),
  );
  await expect(read()).rejects.toThrow("Invalid progression response");
});

it("opens Explore without requesting a membership directory", async () => {
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    overview(request),
  );
  const { router } = setup(speaker.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  await waitFor(() => expect(pathRead).toHaveBeenCalled());
  expect(screen.queryByRole("region", { name: "Belongs to" })).toBeNull();
  expect(pathRead).toHaveBeenCalledTimes(1);
  expect(pathRead.mock.calls[0][0].read).toMatchObject({
    kind: "path_context",
    subject: { kind: "record", record_key: speaker.record_key },
  });
  expect(router.latestLocation.pathname).toBe("/records/" + speaker.record_key);
});
