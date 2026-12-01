import { useContext } from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { createAtlasRouter } from "../../app/router";
import type {
  ProgressionRequest,
  ProgressionView,
  RecordNavigationView,
} from "../../generated/atlas";
import { RouterTestContext } from "../../test/router";
import { detailFixture } from "../../test/fixtures";
import { ContentFields } from "./RecordPresentation";
import ProgressionGraph from "./ProgressionGraph";
import { RecordProgression } from "./RecordProgression";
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

// The reader interaction tests do not need X6's browser-only SVG canvas.
vi.mock("./ProgressionGraphCanvas", () => ({
  ignorePointerFocusForTooltip: () => {},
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

const getProgression = vi.hoisted(() => vi.fn());
const getRelatedRecords = vi.hoisted(() => vi.fn());
const getRecordDetail = vi.hoisted(() => vi.fn());
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getProgression,
  getRelatedRecords,
  getRecordDetail,
}));

const speaker = rootNavigation("feats:SpeakerDefense01");
const heritage = rootNavigation("heritages:BuddingSpeaker01");
const training = rootNavigation("feats:SpeakerTraining1");
const ancestryFeat = rootNavigation("feats:ElvenInstincts01");
const aiuvarin = rootNavigation("heritages:AiuvarinHeritage");
const authoredField = "/system/prerequisites/value/0/value";
const requirement = [
  { kind: "any_of", path: "/0", depth: 0, label: "Any of" },
  {
    kind: "record",
    path: "/0/0",
    depth: 1,
    label: "Budding Speaker",
    navigation: heritage,
  },
  {
    kind: "record",
    path: "/0/1",
    depth: 1,
    label: "Speaker in Training",
    navigation: training,
  },
] satisfies ProgressionView["prerequisites"];

function response(request: ProgressionRequest, fields: Partial<ProgressionView> = {}) {
  return {
    selection: rootNavigation(request.selection.record_key),
    artifact_generation: request.artifact_generation,
    prerequisites: [],
    required_by: { entries: [] },
    ancestry_feat_pools: [],
    access_routes: { entries: [], next_offset: null },
    access_pools: [],
    access_pool: { entries: [], next_offset: null },
    pool: { entries: [] },
    available_through: { entries: [] },
    ...fields,
  } satisfies ProgressionView;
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
              <RecordProgression
                detail={detail}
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
  getProgression.mockReset();
  getRecordDetail.mockReset();
  getRelatedRecords.mockReset();
  getRelatedRecords.mockImplementation(async ({ artifact_generation }) => ({
    artifact_generation,
  }));
});

function setupGraph() {
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    response(request, { prerequisites: requirement }),
  );
  const detail = detailFixture(speaker.record_key, "Speaker’s Defense");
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
          detail={detail}
          visit="graph"
          surface={{ current: null }}
          getScroller={() => null}
          onList={() => {}}
        />
      </RouterTestContext>
    </QueryClientProvider>,
  );

  return { router, path, graphPath };
}

it("opens a record drawer from the graph even without an inherited reference handler", async () => {
  const { router, path, graphPath } = setupGraph();
  const link = await screen.findByRole("link", { name: "Speaker’s Defense" });
  expect(link).toHaveAttribute("href", path);
  fireEvent.click(link);
  expect(
    await screen.findByRole("dialog", { name: "Speaker’s Defense" }),
  ).toBeVisible();
  expect(router.latestLocation.href).toBe(graphPath);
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
    let release!: () => void;
    const pending = new Promise<void>((resolve) => {
      release = resolve;
    });
    vi.spyOn(graphCards, "measureProgressionCards").mockImplementationOnce(
      async (...args) => {
        await pending;
        return originalMeasure(...args);
      },
    );

    fireEvent.click(vertical);
    expect(vertical).toBeChecked();
    expect(feedback.queryByText("Switching layout…")).not.toBeInTheDocument();
    expect(await feedback.findByText("Switching layout…")).toBeVisible();
    expect(painted).toHaveAttribute("data-orientation", "left-to-right");
    expect(screen.getByRole("link", { name: "Speaker’s Defense" })).toBeVisible();
    expect(readGraphOrientation()).toBe("left-to-right");

    fireEvent.click(horizontal);
    await act(async () => release());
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
    { kind: "all_of", path: "/requirements", depth: 0, label: "All of" },
    ...requirement.map((entry) => ({ ...entry, depth: entry.depth + 1 })),
    { kind: "proficiency", path: "/medicine", depth: 1, label: "Trained in Medicine" },
  ] satisfies ProgressionView["prerequisites"];
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    request.selection.record_key === heritage.record_key
      ? response(request, {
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
      : response(request, { prerequisites: requirement }),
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
  expect(getProgression).toHaveBeenCalledTimes(1);
  expect(screen.getByRole("link", { name: "Speaker in Training" })).toBeVisible();
  expect(
    screen.queryByRole("button", { name: "Expand Budding Speaker" }),
  ).not.toBeInTheDocument();
  const title = screen.getByRole("link", { name: "Speaker’s Defense" });
  expect(title).toHaveAttribute("href", "/records/" + speaker.record_key);
  fireEvent.click(title, { metaKey: true });
  expect(onReference).not.toHaveBeenCalled();
  fireEvent.click(title);
  expect(onReference).toHaveBeenCalledWith(
    speaker.record_key,
    title,
    speaker,
    undefined,
    expect.objectContaining({ kind: "progression-list" }),
  );
  expect(router.latestLocation.pathname).toBe("/records/" + heritage.record_key);
  await act(async () => router.history.back());
  expect(screen.getByRole("button", { name: "Progression" })).toBeVisible();
  await act(async () => router.history.forward());
  expect(await screen.findByText("Required by")).toBeVisible();
  expect(await screen.findByText("Trained in Medicine", { exact: true })).toBeVisible();
});

it("shows a terminal match’s additional conditions without loading the branch", async () => {
  const mandatory = [
    { kind: "all_of", path: "/requirements", depth: 0, label: "All of" },
    { ...requirement[1], depth: 1 },
    {
      kind: "unresolved",
      path: "/other",
      depth: 1,
      label: "can't have a patron deity",
    },
  ] satisfies ProgressionView["prerequisites"];
  const reload = vi.fn();
  const stalledBranch = new Promise<ProgressionView>(() => {});
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    request.offset
      ? response(request, { artifact_generation: "changed" })
      : request.selection.record_key === heritage.record_key
        ? response(request, {
            required_by: {
              next_offset: 1,
              entries: [
                {
                  title: "Dependent feat",
                  navigation: speaker,
                  requirements: mandatory,
                  witnesses: [{ path: "/0/0", alternative: false }],
                },
              ],
            },
          })
        : stalledBranch,
  );
  setup(heritage.record_key, reload);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  expect(await screen.findByText("can't have a patron deity")).toBeVisible();
  expect(getProgression).toHaveBeenCalledTimes(1);
  expect(
    screen.queryByRole("link", { name: "Budding Speaker" }),
  ).not.toBeInTheDocument();
  expect(screen.queryByText("All of")).not.toBeInTheDocument();

  fireEvent.click(screen.getByRole("button", { name: "Show more" }));
  fireEvent.click(await screen.findByRole("button", { name: "Reload record" }));
  expect(reload).toHaveBeenCalledOnce();
  expect(screen.queryByText("can't have a patron deity")).not.toBeInTheDocument();
});

it("loads a pool on demand and continues it with the returned offset", async () => {
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    if (request.direction !== "pool") {
      return response(request, {
        ancestry_feat_pools: [{ label: "Elf", trait_key: "elf" }],
      });
    }
    const entry = request.offset ? training : ancestryFeat;
    return response(request, {
      pool: {
        entries: [
          {
            navigation: entry,
            level: request.offset ? 5 : 1,
            title: request.offset ? "Speaker in Training" : "Elven Instincts",
            requirements: [],
            witnesses: [],
          },
        ],
        next_offset: request.offset ? undefined : 1,
      },
    });
  });
  setup(aiuvarin.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  const summary = await screen.findByText("Elf");
  expect(getProgression).toHaveBeenCalledTimes(1);
  fireEvent.click(summary);
  expect(await screen.findByRole("link", { name: "Elven Instincts" })).toBeVisible();
  fireEvent.click(screen.getByRole("button", { name: "Show more" }));
  await waitFor(() =>
    expect(screen.getByRole("link", { name: "Speaker in Training" })).toBeVisible(),
  );
  expect(screen.getByRole("link", { name: "Elven Instincts" })).toBeVisible();
  expect(getProgression).toHaveBeenLastCalledWith(
    expect.objectContaining({ direction: "pool", trait_key: "elf", offset: 1 }),
    expect.any(AbortSignal),
  );
});

it("offers record reload when the progression response is from another generation", async () => {
  const reload = vi.fn();
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    response(request, { artifact_generation: "changed", prerequisites: requirement }),
  );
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
    slot: "Class feat",
    context: [],
    notes: [],
    requirements: [],
    witnesses: [],
  });
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    response(request, {
      access_routes:
        request.direction === "access_routes"
          ? { entries: [route(training, "Second route", 4)] }
          : { entries: [route(speaker, "First route", 1)], next_offset: 12 },
    }),
  );

  const { onReference, router } = setup(heritage.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  expect(
    await screen.findByRole("heading", { name: "Available through" }),
  ).toBeVisible();
  const first = screen.getByRole("link", { name: "First route" });
  fireEvent.click(screen.getByRole("button", { name: "Show more" }));
  expect(await screen.findByRole("link", { name: "Second route" })).toBeVisible();
  expect(first).toBeVisible();
  expect(getProgression.mock.calls[1]?.[0]).toMatchObject({
    direction: "access_routes",
    offset: 12,
  });

  fireEvent.click(first);
  expect(onReference).toHaveBeenCalledWith(
    speaker.record_key,
    first,
    speaker,
    undefined,
    expect.objectContaining({ kind: "progression-list" }),
  );
  expect(router.latestLocation.pathname).toBe("/records/" + heritage.record_key);
});

it("reads only prerequisite branches under Prerequisites and exposes an exact Graph link", async () => {
  const linked = { ...requirement[1], depth: 0, has_prerequisites: true };
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    if (request.selection.record_key === speaker.record_key)
      return response(request, { prerequisites: [linked] });
    if (request.selection.record_key === heritage.record_key)
      return response(request, {
        prerequisites: [{ ...requirement[2], depth: 0, has_prerequisites: true }],
        required_by: {
          entries: [
            {
              navigation: speaker,
              title: "Speaker’s Defense",
              requirements: [],
              witnesses: [],
            },
          ],
        },
      });
    return response(request, {
      prerequisites: [
        {
          kind: "unresolved",
          label: "A performance of your own",
          path: "/0",
          depth: 0,
        },
      ],
    });
  });
  setup(speaker.record_key);
  fireEvent.click(screen.getByRole("button", { name: "Progression" }));
  fireEvent.click(
    await screen.findByRole("button", { name: "Expand Budding Speaker" }),
  );
  fireEvent.click(
    await screen.findByRole("button", { name: "Expand Speaker in Training" }),
  );
  expect(await screen.findByText("A performance of your own")).toBeVisible();
  expect(
    screen.queryByRole("link", { name: "Speaker’s Defense" }),
  ).not.toBeInTheDocument();
  expect(screen.queryByRole("heading", { name: "Leads to" })).not.toBeInTheDocument();
  const href = screen
    .getByRole("link", { name: "View Budding Speaker in graph" })
    .getAttribute("href");
  expect(
    new URL(href!, "http://localhost").searchParams.get("record_progression_view"),
  ).toBe("graph");
  expect(getProgression.mock.calls.map(([request]) => request.direction)).toEqual([
    "branch",
    "branch",
    "branch",
  ]);
});
