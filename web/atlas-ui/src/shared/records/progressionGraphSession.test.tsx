import { groupRemoval, planRemoval } from "./progressionGraphProposal";
import type { ProgressionGraphRoot } from "./progressionBranchScan";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import type {
  ProgressionAccessEntryView,
  ProgressionChoiceSourceView,
  ProgressionEntryView,
  ProgressionSubjectRequest,
  ProgressionSubjectResponse,
  ProgressionRequest,
  ProgressionRequirementView,
  ProgressionView,
} from "../../generated/atlas";
import { deferred } from "../../test/deferred";
import { emptyPathContext } from "../../test/progression";
import { detailFixture } from "../../test/fixtures";
import {
  relationUses,
  type GraphContents,
  type GraphChoice,
} from "./progressionGraphModel";
import * as arrangement from "./progressionGraphArrangement";
import { measureProgressionCards } from "./progressionGraphCards";
import { loadingFeedbackDelay } from "../ui/LoadingStatus";
import {
  GraphClearanceError,
  type BranchInspection,
  useOpeningInspection,
  transferGraph,
  type GraphVisitSnapshot,
  useProgressionGraph,
} from "./progressionGraphSession";
import {
  recordProgressionRoot,
  type ProgressionGraphRootRead,
} from "./recordExploreQueries";
import { progressionVisitKey } from "./progressionVisit";
import { graphInspectionTarget } from "./progressionGraphVisit";
import { rootNavigation } from "./useReferenceReading";

const tab = vi.hoisted(() => ({ active: true }));
vi.mock("../../app/DesktopTabContext", async (original) => ({
  ...(await original<typeof import("../../app/DesktopTabContext")>()),
  useDesktopTab: () => tab,
}));

const getProgressionSubject = vi.hoisted(() => vi.fn());
const getProgressionDirections = vi.hoisted(() => vi.fn());
const getProgression = vi.hoisted(() => vi.fn());
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getProgression,
  getProgressionDirections,
  getProgressionSubject,
}));
vi.mock("./progressionGraphCards", () => ({
  measureProgressionCards: vi.fn(
    async ({ items }: GraphContents) =>
      new Map([...items.keys()].map((id) => [id, { width: 160, height: 50 }])),
  ),
}));

const subject = rootNavigation("feats:SubjectRecord001");
const prerequisite = rootNavigation("feats:TrainedRecord001");
const target = rootNavigation("feats:OptionRecord0001");
const detail = detailFixture(subject.record_key, "Subject record");
const authoredPath = "/requirements/0/expression";
const surface = { current: null };

function response(request: ProgressionRequest, result: ProgressionView["result"]) {
  return {
    record: { navigation: rootNavigation(request.record_key), title: "Record" },
    artifact_generation: request.artifact_generation,
    result,
  } satisfies ProgressionView;
}

function graphRoot(prerequisites: ProgressionRequirementView[] = []) {
  return {
    record: { navigation: subject, title: "Subject record" },
    artifact_generation: detail.artifact_generation,
    result: {
      kind: "graph_root",
      workspace_header: { has_progression: true },
      prerequisites,
    },
  } satisfies ProgressionGraphRootRead;
}

function runGraph(recordRoot: ProgressionGraphRootRead) {
  return runGraphRoot({
    kind: "record",
    detail: recordProgressionRoot(detail),
    recordRoot,
    incomingSettled: true,
  });
}

function runGraphRoot(root: ProgressionGraphRoot) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  function Wrapper({ children }: { children: ReactNode }) {
    return <QueryClientProvider client={client}>{children}</QueryClientProvider>;
  }
  const hook = renderHook(() => useProgressionGraph(root, "visit", surface), {
    wrapper: Wrapper,
  });
  return {
    ...hook,
    client,
    close: () => {
      hook.unmount();
      client.clear();
    },
  };
}

function emptyBranch(request: ProgressionRequest) {
  const { read } = request;
  switch (read.kind) {
    case "graph":
      return response(request, {
        ...read,
        subject: { kind: "record", record_key: request.record_key },
        page: { links: [], dependents: [] },
      });
    case "prerequisites":
      return response(request, { kind: "prerequisites", prerequisites: [] });
    case "required_by":
      return response(request, { kind: "required_by", page: { entries: [] } });
    default:
      throw new Error(`Unexpected progression read: ${read.kind}`);
  }
}

beforeEach(() => {
  getProgression.mockReset();
  getProgressionDirections.mockReset();
  getProgressionSubject.mockReset().mockImplementation(emptyPathContext);
});

it.each(["success", "failure"])(
  "repairs an evicted direction after %s without looping on failures",
  async (mode) => {
    const id = "record:" + prerequisite.record_key;
    const family = { links: [], facts: [], contributions: [], record_routes: [] };
    getProgressionDirections.mockResolvedValue({
      artifact_generation: detail.artifact_generation,
      visits: [
        {
          record_key: prerequisite.record_key,
          evidence: { incoming: family, outgoing: family, prerequisites: [] },
        },
      ],
    });
    let repairs = 0;
    getProgression.mockImplementation(async (request: ProgressionRequest) => {
      if (
        request.record_key === prerequisite.record_key &&
        request.read.kind === "required_by"
      ) {
        repairs++;
        if (mode === "failure") throw new Error("page unavailable");
      }
      return emptyBranch(request);
    });
    const graph = runGraph(
      graphRoot([
        {
          body: {
            kind: "record",
            record_key: prerequisite.record_key,
            qualification: "plain",
          },
          label: "Prerequisite",
          navigation: prerequisite,
          path: authoredPath,
        },
      ]),
    );
    try {
      await waitFor(() => expect(graph.result.current.frame).toBeDefined());
      act(() => graph.result.current.setVisible([id]));
      await waitFor(() => expect(repairs).toBe(1));
      await waitFor(() => expect(graph.client.isFetching()).toBe(0));
      act(() => graph.result.current.setVisible([]));
      graph.client.removeQueries({
        queryKey: ["progression", detail.artifact_generation, prerequisite.record_key],
      });
      act(() => graph.result.current.setVisible([id]));
      await waitFor(() => expect(graph.result.current.branches.has(id)).toBe(true));
      await waitFor(() => expect(graph.client.isFetching()).toBe(0));
      expect(repairs).toBe(mode === "success" ? 2 : 1);
    } finally {
      graph.close();
    }
  },
);

it("opens new inspector rows together without hiding drawn rows or restarting on retry", () => {
  const row = (name: string): BranchInspection["rows"][number] => ({
    choice: {
      kind: "dependent",
      id: name,
      label: name,
      item: { kind: "record", label: name },
      requirementLabel: "Subject",
      clause: {
        body: {
          kind: "record",
          record_key: subject.record_key,
          qualification: "plain",
        },
        path: authoredPath,
        label: "Subject",
        navigation: subject,
      },
    },
  });
  const drawn = { ...row("Drawn"), connector: "line" };
  const pending: BranchInspection = {
    pending: true,
    rows: [drawn, row("Discovered")],
    outcomePages: [{ links: [], dependents: [] }],
  };
  vi.useFakeTimers();
  try {
    const hook = renderHook(
      ({ selected, branch }) => useOpeningInspection(selected, branch),
      { initialProps: { selected: "first", branch: pending } },
    );
    expect(hook.result.current?.rows).toEqual([drawn]);
    expect(hook.result.current?.outcomePages).toBeUndefined();
    const complete = { ...pending, pending: false };
    hook.rerender({ selected: "first", branch: complete });
    expect(hook.result.current).toEqual(complete);
    hook.rerender({ selected: "slow", branch: pending });
    act(() => vi.advanceTimersByTime(loadingFeedbackDelay - 1));
    expect(hook.result.current?.rows).toEqual([drawn]);
    act(() => vi.advanceTimersByTime(1));
    expect(hook.result.current).toEqual(pending);
    const failure = { ...pending, error: new Error("one group failed") };
    hook.rerender({ selected: "retry", branch: failure });
    expect(hook.result.current).toEqual(failure);
    hook.rerender({ selected: "retry", branch: pending });
    expect(hook.result.current).toEqual(pending);
    hook.unmount();
  } finally {
    vi.useRealTimers();
  }
});

it("reveals prepared answers immediately while Required by is pending", () => {
  const branch: BranchInspection = {
    pending: true,
    rows: [
      {
        choice: {
          id: "answer",
          kind: "access",
          source: "origin",
          target: "member",
          label: "Class feat",
          item: { kind: "record", label: "Class feat", navigation: target },
          route: {
            kind: "build_link",
            id: "answer",
            role: "membership",
            label: "Member",
            level: null,
            evidence: null,
          },
        },
      },
    ],
  };
  const hook = renderHook(() => useOpeningInspection("active", branch, true));
  expect(hook.result.current).toBe(branch);
  hook.unmount();
});

it("leaves the previous inspector's focus behind when selecting a different card", async () => {
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    emptyBranch(request),
  );
  const graph = runGraph(
    graphRoot([
      {
        body: {
          kind: "record",
          record_key: prerequisite.record_key,
          qualification: "plain",
        },
        path: authoredPath,
        label: "Prerequisite record",
        navigation: prerequisite,
      },
    ]),
  );
  try {
    await waitFor(() =>
      expect(graph.result.current.frame?.layout.edges).toHaveLength(1),
    );
    const root = graph.result.current.selected;
    const other = graph.result.current.frame!.layout.nodes.find(
      (node) => node.id !== root,
    )!.id;
    const entry = {
      inspectorTop: 120,
      focus: { control: "Show prerequisite in graph" },
    };
    act(() => {
      graph.result.current.rememberBookmark({ fullscreen: true, entry });
      graph.result.current.select(root);
    });
    await waitFor(() => expect(graph.result.current.bookmark?.entry).toEqual(entry));
    act(() => graph.result.current.select(other));
    await waitFor(() => expect(graph.result.current.selected).toBe(other));
    expect(graph.result.current.bookmark?.fullscreen).toBe(true);
    expect(graph.result.current.bookmark?.entry).toEqual({ inspectorTop: 0 });
    await waitFor(() =>
      expect(graph.result.current.inspection.get("up")?.pending).toBe(false),
    );
    const selectedTarget = graph.result.current.activeTarget;
    act(() => graph.result.current.rememberBookmark({ entry: { inspectorTop: 56 } }));
    await waitFor(() =>
      expect(graph.result.current.bookmark?.entry?.inspectorTop).toBe(56),
    );
    expect(graph.result.current.activeTarget).toBe(selectedTarget);
  } finally {
    graph.close();
  }
});

it.each([
  { action: "queue", edges: 3, undoEdges: 2 },
  { action: "change selection", edges: 2, undoEdges: 1 },
  { action: "collapse", edges: 0, undoEdges: 1 },
  { action: "stale confirmed cut", edges: 3, undoEdges: 2 },
  { action: "replace frame", edges: 1, undoEdges: undefined },
] as const)(
  "reconciles an in-flight expansion when the next action is $action",
  async ({ action, edges, undoEdges }) => {
    const requirement = (navigation: typeof subject): ProgressionRequirementView => ({
      body: {
        kind: "record",
        record_key: navigation.record_key,
        qualification: "plain",
      },
      path: authoredPath,
      label: navigation.record_key,
      navigation,
    });
    const dependent = (navigation: typeof subject) => ({
      title: navigation.record_key,
      navigation,
      requirements: [requirement(subject)],
      witnesses: [
        { path: authoredPath, alternative: false, retain_requirement: false },
      ],
    });
    getProgression.mockImplementation(async (request: ProgressionRequest) =>
      request.read.kind === "required_by" && request.record_key === subject.record_key
        ? response(request, {
            kind: "required_by",
            page: {
              entries: [
                dependent(target),
                dependent(rootNavigation("feats:OptionRecord0002")),
              ],
            },
          })
        : emptyBranch(request),
    );
    const graph = runGraph(graphRoot([requirement(prerequisite)]));
    let release!: () => void;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    try {
      await waitFor(() =>
        expect(graph.result.current.inspection.get("down")?.rows).toHaveLength(2),
      );
      const [first, second] = graph.result.current.inspection.get("down")!.rows;
      const root = graph.result.current.selected;
      const other = graph.result.current.frame!.layout.nodes.find(
        (node) => node.id !== root,
      )!.id;
      const measure = vi.mocked(measureProgressionCards);
      const sizes = measure.getMockImplementation()!;
      const started = vi.fn();
      measure.mockImplementationOnce(async (...args) => {
        started();
        await gate;
        return sizes(...args);
      });
      const firstCommit = vi.fn();
      act(() =>
        graph.result.current.operate(
          { kind: "add", id: root, direction: "down", choice: first.choice },
          firstCommit,
        ),
      );
      await waitFor(() => expect(started).toHaveBeenCalledOnce());
      const secondCommit = vi.fn();
      const cutCommit = vi.fn();
      act(() => {
        if (action === "replace frame") {
          // A retained visit can be replaced while the old layout is pending.
          graph.client.setQueryData<GraphVisitSnapshot>(
            progressionVisitKey("visit", detail.artifact_generation, subject, "graph"),
            (saved) =>
              saved?.frame && {
                ...saved,
                frame: { ...saved.frame, version: Symbol() },
              },
          );
        } else if (action === "change selection") graph.result.current.select(other);
        else if (action === "collapse")
          graph.result.current.operate({ id: root, kind: "collapse-up" }, secondCommit);
        else {
          graph.result.current.operate(
            { kind: "add", id: root, direction: "down", choice: second.choice },
            secondCommit,
          );
          if (action === "stale confirmed cut") {
            const plan = planRemoval(graph.result.current.frame!, {
              kind: "remove-selection",
              id: other,
              nodes: [other],
            })!;
            graph.result.current.operate(plan, cutCommit);
          }
        }
      });
      release();
      await waitFor(() => {
        expect(graph.result.current.batchPending).toBe(false);
        expect(graph.result.current.frame?.layout.edges).toHaveLength(edges);
      });
      if (action === "stale confirmed cut") expect(cutCommit).not.toHaveBeenCalled();
      if (action === "replace frame") {
        await waitFor(() =>
          expect(graph.result.current.choiceOperation(first.choice)).toBeUndefined(),
        );
        expect(firstCommit).not.toHaveBeenCalled();
        expect(graph.result.current.undo).toBeUndefined();
        return;
      }
      if (action !== "change selection")
        await waitFor(() => expect(secondCommit).toHaveBeenCalledOnce());

      expect(firstCommit).toHaveBeenCalledTimes(action === "collapse" ? 0 : 1);
      if (action === "change selection")
        expect(graph.result.current.selected).toBe(other);
      act(() => graph.result.current.undo!());
      await waitFor(() =>
        expect(graph.result.current.frame?.layout.edges).toHaveLength(undoEdges),
      );
      expect(graph.result.current.undo).toBeUndefined();
    } finally {
      release();
      graph.close();
    }
  },
);

it.each(["hidden tab", "closed picker"])(
  "pauses after an in-flight page with a %s and resumes at the next offset",
  async (reason) => {
    const offsets: number[] = [];
    let release!: () => void;
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    getProgression.mockImplementation(async (request: ProgressionRequest) => {
      if (
        request.read.kind !== "required_by" ||
        request.record_key !== subject.record_key
      )
        return emptyBranch(request);
      const { offset } = request.read;
      offsets.push(offset);
      if (offset === 12) await held;
      return response(request, {
        kind: "required_by",
        page: { entries: [], next_offset: offset < 24 ? offset + 12 : undefined },
      });
    });
    const graph = runGraph(graphRoot());
    try {
      await waitFor(() => expect(offsets).toEqual([0]));
      const id = graph.result.current.selected;
      act(() => graph.result.current.setDemand({ id }));
      await waitFor(() => expect(offsets).toEqual([0, 12]));
      function open(active: boolean) {
        if (reason === "hidden tab") {
          tab.active = active;
          graph.rerender();
        } else {
          act(() => graph.result.current.setDemand(active ? { id } : undefined));
        }
      }
      open(false);
      release();
      await waitFor(() => expect(graph.client.isFetching()).toBe(0));
      expect(offsets).toEqual([0, 12]);
      open(true);
      await waitFor(() => expect(offsets).toEqual([0, 12, 24]));
      await waitFor(() =>
        expect(graph.result.current.inspection.get("down")?.pending).toBe(false),
      );
    } finally {
      tab.active = true;
      release();
      graph.close();
    }
  },
);

it("continues reading the same entry's rows while its drawn connection is open", async () => {
  const subjectRequirement = {
    body: { kind: "record", record_key: subject.record_key, qualification: "plain" },
    path: authoredPath,
    label: "Subject record",
    navigation: subject,
  } satisfies ProgressionRequirementView;
  const root = graphRoot([
    {
      ...subjectRequirement,
      body: { ...subjectRequirement.body, record_key: prerequisite.record_key },
      label: "Prerequisite record",
      navigation: prerequisite,
    },
  ]);
  let releasePage!: () => void;
  const pageGate = new Promise<void>((resolve) => {
    releasePage = resolve;
  });
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    if (
      request.read.kind !== "required_by" ||
      request.record_key !== subject.record_key
    )
      return emptyBranch(request);
    if (request.read.offset === 0) {
      return response(request, {
        kind: "required_by",
        page: { entries: [], next_offset: 12 },
      });
    }
    await pageGate;
    return response(request, {
      kind: "required_by",
      page: {
        entries: [
          {
            title: "Later dependent",
            navigation: target,
            requirements: [subjectRequirement],
            witnesses: [
              { path: authoredPath, alternative: false, retain_requirement: false },
            ],
          },
        ],
      },
    });
  });
  const graph = runGraph(root);
  try {
    await waitFor(() =>
      expect(graph.result.current.frame?.layout.edges).toHaveLength(1),
    );
    const id = graph.result.current.frame!.layout.edges[0].id;
    const selected = graph.result.current.selected;
    act(() => graph.result.current.setDemand({ id: selected }));
    act(() => graph.result.current.selectConnector(id));
    await waitFor(() =>
      expect(graph.result.current.relationship).toEqual({ kind: "connector", id }),
    );
    expect(graph.result.current.selected).toBe(selected);
    act(() => {
      graph.result.current.rememberBookmark({ entry: { inspectorTop: 320 } });
      graph.result.current.rememberBookmark({
        details: { focus: { control: "source" } },
      });
      graph.result.current.rememberBookmark({ details: { inspectorTop: 120 } });
    });
    await waitFor(() =>
      expect(graph.result.current.bookmark).toMatchObject({
        entry: { inspectorTop: 320 },
        details: { inspectorTop: 120, focus: { control: "source" } },
      }),
    );
    releasePage();
    await waitFor(() =>
      expect(graph.result.current.inspection.get("down")?.rows).toEqual([
        expect.objectContaining({
          choice: expect.objectContaining({ label: "Later dependent" }),
        }),
      ]),
    );
    act(() => graph.result.current.selectConnector());
    await waitFor(() => expect(graph.result.current.relationship).toBeUndefined());
    expect(graph.result.current.bookmark?.entry?.inspectorTop).toBe(320);
    expect(graph.result.current.bookmark?.details).toBeUndefined();
    expect(graph.result.current.selected).toBe(selected);
  } finally {
    releasePage();
    graph.close();
  }
});

it("keeps each Chelaxian Scion listing and its requirements through selection and drawing", async () => {
  const routeRequirement = {
    body: { kind: "authored_text" },
    label: "An authored condition",
    path: authoredPath,
  } satisfies ProgressionRequirementView;
  const option = {
    title: "Knowledge is Power",
    level: 6,
    navigation: target,
    requirements: [],
    witnesses: [],
    routes: [4, 8].map((level) => ({
      notes: [level === 4 ? "Leroung" : "Charthagnion"],
      id: `offer-${level}`,
      kind: "offer" as const,
      label: "Archetype feat",
      provider: subject.record_key,
      target: target.record_key,
      printed_level: 6,
      route_level: { kind: "offered" as const, level },
      mechanism: {
        kind: "archetype_feat" as const,
        skill_feat: false,
      },
      qualification: {
        prerequisite_policy: "applies" as const,
        route_requirements:
          level === 8
            ? { kind: "required" as const, requirements: [routeRequirement] }
            : { kind: "covered" as const },
      },
    })),
  } satisfies ProgressionEntryView;
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    if (request.read.kind === "graph" && request.read.direction === "outgoing")
      return response(request, {
        ...request.read,
        subject: { kind: "record", record_key: request.record_key },
        page: { links: [], dependents: [], record_routes: [option] },
      });
    return emptyBranch(request);
  });
  const graph = runGraph(graphRoot());
  try {
    await waitFor(() =>
      expect(graph.result.current.inspection.get("down")?.rows).toHaveLength(2),
    );
    const [, row] = graph.result.current.inspection.get("down")!.rows;
    expect(row.connector).toBeUndefined();
    act(() => graph.result.current.selectRelationship("down", row.choice.id));
    await waitFor(() =>
      expect(graph.result.current.relationship).toMatchObject({
        kind: "choice",
        row: {
          choice: {
            route: { id: "offer-8", route_level: { kind: "offered", level: 8 } },
          },
        },
      }),
    );
    expect(graph.result.current.connector).toBeUndefined();
    expect(graph.result.current.frame?.layout.edges).toHaveLength(0);
    expect(graph.result.current.inspection.get("down")?.rows).toHaveLength(2);
    expect(graph.result.current.relationshipError).toBeUndefined();
    expect(graph.result.current.explanation?.routes).toEqual([option.routes[1]]);
    expect(graph.result.current.explanation?.requirements).toEqual([]);
    act(() =>
      graph.result.current.operate(
        {
          kind: "add",
          id: graph.result.current.selected,
          direction: "down",
          choice: row.choice,
        },
        () => {},
      ),
    );
    await waitFor(() =>
      expect(graph.result.current.frame?.layout.edges).toHaveLength(1),
    );
    const drawnRow = graph.result.current.inspection
      .get("down")
      ?.rows.find(({ choice }) => choice.id === row.choice.id);
    expect(drawnRow?.connector).toBeDefined();
    act(() => graph.result.current.selectConnector());
    await waitFor(() => expect(graph.result.current.relationship).toBeUndefined());
    act(() => graph.result.current.selectRelationship("down", drawnRow!.choice.id));
    await waitFor(() =>
      expect(graph.result.current.relationship).toMatchObject({
        kind: "choice",
        row: { choice: { route: { id: "offer-8" } } },
      }),
    );
    expect(graph.result.current.connector).toBeUndefined();
    expect(graph.result.current.explanation?.routes).toEqual([option.routes[1]]);

    const [otherRow] = graph.result.current.inspection.get("down")!.rows;
    act(() =>
      graph.result.current.operate(
        {
          kind: "add",
          id: graph.result.current.selected,
          direction: "down",
          choice: otherRow.choice,
        },
        () => {},
      ),
    );
    await waitFor(() =>
      expect(graph.result.current.frame?.layout.edges[0]?.access).toHaveLength(2),
    );
    expect(graph.result.current.explanation?.routes).toEqual([option.routes[1]]);
    act(() => graph.result.current.selectConnector(drawnRow!.connector));
    await waitFor(() => {
      expect(graph.result.current.relationship?.kind).toBe("connector");
      expect(graph.result.current.explanation?.routes).toEqual(
        expect.arrayContaining(option.routes),
      );
      expect(graph.result.current.explanation?.requirements).toEqual([]);
    });
    expect(getProgression.mock.calls.map(([request]) => request)).not.toContainEqual(
      expect.objectContaining({
        record_key: target.record_key,
        read: expect.objectContaining({ kind: "prerequisites" }),
      }),
    );
  } finally {
    graph.close();
  }
});

function offer(source: string, navigation: typeof target): GraphChoice {
  const id = "offer-" + navigation.record_key;
  return {
    kind: "access",
    id,
    source,
    target: "record:" + navigation.record_key,
    label: "Choice",
    item: { kind: "record", label: "Choice", navigation },
    route: {
      kind: "offer",
      id,
      label: "Class feat",
      provider: source.slice("record:".length),
      target: navigation.record_key,
      mechanism: { kind: "class_feat" },
      printed_level: 1,
      route_level: { kind: "printed" },
    },
  };
}

it.each(["independent", "dependent"])(
  "rechecks an exact connection cut when the preceding addition is %s",
  async (attachment) => {
    getProgression.mockImplementation(emptyBranch);
    const graph = runGraph(graphRoot());
    try {
      await waitFor(() => expect(graph.result.current.frame).toBeDefined());
      const root = graph.result.current.selected;
      const add = (id: string, navigation: typeof target) =>
        graph.result.current.operate(
          { kind: "add", id, direction: "down", choice: offer(id, navigation) },
          () => {},
        );
      act(() => add(root, target));
      await waitFor(() =>
        expect(graph.result.current.frame!.canvas.relations.size).toBe(1),
      );
      const frame = graph.result.current.frame!;
      const [edge] = frame.canvas.relations.values();
      const [use] = relationUses(edge);
      const plan = planRemoval(frame, {
        kind: "remove-connection",
        id: edge.source,
        use,
      })!;
      expect(plan.effects.wider).toBe(false);
      const cut = vi.fn();
      const independent = attachment === "independent";
      act(() => {
        add(independent ? root : edge.target, prerequisite);
        graph.result.current.operate(plan, cut);
      });
      await waitFor(() => expect(graph.result.current.batchPending).toBe(false));
      const after = graph.result.current.frame!.canvas;
      expect(after.items.has("record:" + prerequisite.record_key)).toBe(true);
      expect(after.items.has(edge.target)).toBe(!independent);
      expect(cut).toHaveBeenCalledTimes(independent ? 1 : 0);
      if (independent) {
        act(() => graph.result.current.undo!());
        await waitFor(() =>
          expect(graph.result.current.frame!.canvas.relations.size).toBe(2),
        );
      }
    } finally {
      graph.close();
    }
  },
);

it("does not redraw an indirect prerequisite after its card was removed", async () => {
  const trained: ProgressionRequirementView = {
    body: {
      kind: "proficiency",
      subject: { kind: "skill", name: "Medicine" },
      minimum: "trained",
      rank_label: "Trained",
    },
    path: "/first",
    label: "Trained in Medicine",
    shareable: true,
    subject_key: "medicine-trained",
  };
  const battle: ProgressionRequirementView = {
    body: {
      kind: "record",
      record_key: prerequisite.record_key,
      qualification: "plain",
    },
    label: "Battle Medicine",
    navigation: prerequisite,
    path: "/second",
    shareable: true,
    has_prerequisites: true,
  };
  const tree: ProgressionRequirementView[] = [
    {
      body: { kind: "all_of", children: [trained, battle] },
      label: "All of",
      path: "/requirements",
    },
  ];
  getProgression.mockImplementation(emptyBranch);
  const graph = runGraph({
    ...graphRoot(tree),
    prerequisite_branches: [
      {
        record_key: prerequisite.record_key,
        prerequisites: [{ ...trained, path: "/battle-training" }],
      },
    ],
  });
  try {
    await waitFor(() =>
      expect(graph.result.current.inspection.get("up")?.rows.some((r) => r.via)).toBe(
        true,
      ),
    );
    const { frame, inspection, selected, operate } = graph.result.current;
    const { choice } = inspection.get("up")!.rows.find((r) => r.via)!;
    const training = "requirement:medicine-trained";
    const plan = planRemoval(frame!, { kind: "remove-card", id: training })!;
    expect(plan.effects.wider).toBe(true);
    const draw = vi.fn();
    act(() => {
      operate(plan, () => {});
      operate({ kind: "draw-line", id: selected, direction: "up", choice }, draw);
    });
    await waitFor(() => expect(graph.result.current.batchPending).toBe(false));
    expect(graph.result.current.frame!.canvas.items.has(training)).toBe(false);
    expect(graph.result.current.frame!.graph.hidden?.size).toBe(2);
    expect(draw).not.toHaveBeenCalled();
  } finally {
    graph.close();
  }
});

it.each(["recover", "exhaust", "fault"])(
  "keeps a failed addition atomic and allows the next draw (%s)",
  async (scenario) => {
    getProgression.mockImplementation(emptyBranch);
    const graph = runGraph(graphRoot());
    const place = vi.spyOn(arrangement, "arrangeDrawing");
    try {
      await waitFor(() => expect(graph.result.current.frame).toBeDefined());
      const before = graph.result.current.frame!;
      const source = graph.result.current.selected;
      const choice = offer(source, target);
      const publish = vi.fn();
      const draw = () =>
        act(() =>
          graph.result.current.operate(
            { kind: "add", id: source, direction: "down", choice },
            publish,
          ),
        );
      const failure = () => {
        const status = graph.result.current.choiceOperation(choice);
        return status?.status === "failed" ? status.error : undefined;
      };
      const fault = new Error("unexpected layout fault");
      if (scenario === "fault") place.mockRejectedValueOnce(fault);
      else place.mockResolvedValueOnce(undefined);
      draw();
      await waitFor(() => expect(failure()).toBeDefined());
      expect(graph.result.current.frame).toBe(before);
      expect(graph.result.current.undo).toBeUndefined();
      expect(publish).not.toHaveBeenCalled();
      if (scenario === "fault") {
        expect(failure()).toBe(fault);
        draw();
      } else {
        expect(failure()).toBeInstanceOf(GraphClearanceError);
        const retry = (failure() as GraphClearanceError).retry!;
        if (scenario === "exhaust") place.mockResolvedValueOnce(undefined);
        act(() => retry());
        await waitFor(() => expect(place.mock.lastCall?.[2].wider).toBe(true));
        if (scenario === "exhaust") {
          await waitFor(() => expect(failure()).toBeInstanceOf(GraphClearanceError));
          expect((failure() as GraphClearanceError).retry).toBeUndefined();
          expect(graph.result.current.frame).toBe(before);
          expect(graph.result.current.undo).toBeUndefined();
          draw();
        }
      }
      await waitFor(() =>
        expect(graph.result.current.frame?.canvas.relations.size).toBe(1),
      );
      expect(graph.result.current.frame?.layout.edges[0].access?.[0].id).toBe(
        choice.id,
      );
      expect(publish).toHaveBeenCalledTimes(1);
      expect(failure()).toBeUndefined();
      act(() => graph.result.current.undo!());
      await waitFor(() => expect(graph.result.current.frame).toStrictEqual(before));
      expect(graph.result.current.undo).toBeUndefined();
    } finally {
      place.mockRestore();
      graph.close();
    }
  },
);

it("retains the source frame without borrowing another answer's inspector or generation", async () => {
  getProgression.mockImplementation(async (request: ProgressionRequest) =>
    emptyBranch(request),
  );
  const graph = runGraph(graphRoot());
  try {
    await waitFor(() => expect(graph.result.current.frame).toBeDefined());
    const generation = detail.artifact_generation;
    const frame = graph.result.current.frame!;
    const source = { kind: "record" as const, record_key: subject.record_key };
    const wizard = { ...source, visit_scope: "wizard" };
    const fighter = { ...source, visit_scope: "fighter" };
    const anchor = {
      subject: source,
      title: "Natural Ambition",
      witness: "offer",
      role: "provider" as const,
      option_count: 212,
    };
    const before: GraphVisitSnapshot = {
      generation,
      frame,
      active: { anchor: frame.graph.anchor, target: wizard },
      disclosures: new Map([["wizard", true]]),
      bookmark: { entry: { inspectorTop: 41 }, fullscreen: true },
    };
    expect(graphInspectionTarget(before)).toEqual(wizard);
    expect(transferGraph(before, wizard, anchor, generation)).toBe(before);
    expect(transferGraph(before, wizard, undefined, generation)).toBeUndefined();
    expect(
      transferGraph(
        before,
        wizard,
        { ...anchor, visit_scope: "unrelated" },
        generation,
      ),
    ).toBeUndefined();
    expect(transferGraph(before, fighter, undefined, generation)).toBeUndefined();
    expect(transferGraph(before, fighter, anchor, "expired")).toBeUndefined();
    expect(
      transferGraph(
        { ...before, staleError: new Error("stale") },
        fighter,
        anchor,
        generation,
      ),
    ).toBeUndefined();
    const after = transferGraph(before, fighter, anchor, generation)!;
    expect(after.frame).toBe(before.frame);
    expect(graphInspectionTarget(after)).toEqual(fighter);
    expect(after.disclosures).toBeUndefined();
    expect(after.bookmark).toMatchObject({
      entry: { inspectorTop: 0 },
      fullscreen: true,
    });
    expect(before.bookmark?.entry?.inspectorTop).toBe(41);
    expect(graphInspectionTarget(before)).toEqual(wizard);
  } finally {
    graph.close();
  }
});

it("draws confirmed pool members during a delayed continuation and retries only the missing page", async () => {
  const pool = { kind: "pool" as const, key: "pool:elf" };
  const member = (
    title: string,
    navigation: typeof target,
  ): ProgressionAccessEntryView => ({
    id: "member:" + navigation.record_key,
    title,
    navigation,
    requirements: { kind: "included", tree: [], witnesses: [] },
    context: [],
    routes: [],
  });
  const source = (
    label: string,
    navigation: typeof target,
    visit_scope: string,
  ): ProgressionChoiceSourceView => ({
    provider: {
      label,
      navigation,
      subject: { kind: "record", record_key: navigation.record_key },
    },
    choice: {
      subject: pool,
      title: "Elf feats",
      role: "pool",
      witness: navigation.record_key,
      step: {
        offer: navigation.record_key,
        provider: navigation.record_key,
        pool: "elf",
        purpose: "ancestry",
      },
      visit_scope,
    },
  });
  let release!: () => void;
  const held = new Promise<void>((resolve) => {
    release = resolve;
  });
  let attempts = 0;
  const reads: ProgressionSubjectRequest["read"][] = [];
  getProgression.mockImplementation(emptyBranch);
  getProgressionSubject.mockImplementation(
    async (request: ProgressionSubjectRequest): Promise<ProgressionSubjectResponse> => {
      const { read, key, artifact_generation } = request;
      if (read.kind === "path_context") return emptyPathContext(request);
      reads.push(read);
      if (read.kind === "choice_sources")
        return {
          key,
          artifact_generation,
          result: { ...read, page: { entries: [source("Native", subject, "native")] } },
        };
      if (read.kind !== "choice_options") throw new Error("Unexpected subject read");
      if (++attempts === 1) {
        await held;
        throw new Error("member page failed");
      }
      return {
        key,
        artifact_generation,
        result: {
          ...read,
          page: {
            entries: [member("Second", prerequisite)],
            member_counts_complete: true,
          },
        },
      };
    },
  );
  const graph = runGraphRoot({
    kind: "choice",
    generation: detail.artifact_generation,
    subject: pool,
    overview: {
      kind: "choice_overview",
      node: { label: "Elf feats", subject: pool, option_count: 2 },
      sources: { entries: [source("Restricted", target, "adopted")], next_offset: 1 },
      options: {
        entries: [member("First", target)],
        next_offset: 1,
        member_counts_complete: true,
      },
    },
  });
  const branch = () => graph.result.current.inspection.get("down");
  try {
    await waitFor(() =>
      expect(
        graph.result.current.inspection.get("up")?.rows.map((r) => r.choice.label),
      ).toEqual(["Restricted", "Native"]),
    );
    expect(attempts).toBe(0);
    act(() =>
      graph.result.current.setDemand({
        id: graph.result.current.selected,
      }),
    );
    await waitFor(() => expect(branch()?.pending).toBe(true));
    const first = branch()!.rows[0].choice;
    act(() =>
      graph.result.current.operate(
        {
          kind: "add",
          id: graph.result.current.selected,
          direction: "down",
          choice: first,
        },
        () => {},
      ),
    );
    await waitFor(() => expect(branch()?.rows[0].connector).toBeTruthy());
    release();
    await waitFor(() => expect(branch()?.error?.message).toBe("member page failed"));
    expect(branch()?.rows[0].connector).toBeTruthy();
    act(() => graph.result.current.retryInspection("down"));
    await waitFor(() =>
      expect(branch()?.rows.map((r) => r.choice.label)).toEqual(["First", "Second"]),
    );
    expect(branch()?.rows[0].connector).toBeTruthy();
    expect(branch()?.rows[1].connector).toBeUndefined();
    expect(branch()?.error).toBeUndefined();
    expect(reads.filter((read) => read.kind === "choice_sources")).toEqual([
      { kind: "choice_sources", offset: 1 },
    ]);
    expect(reads.filter((read) => read.kind === "choice_options")).toEqual([
      { kind: "choice_options", offset: 1 },
      { kind: "choice_options", offset: 1 },
    ]);
  } finally {
    release();
    graph.close();
  }
});

it("adds only missing slots as one versioned batch, rejects a stale replay and undoes the set", async () => {
  const levels = [1, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20];
  getProgression.mockImplementation(async (request: ProgressionRequest) => {
    const { read } = request;
    if (
      request.record_key !== subject.record_key ||
      read.kind !== "graph" ||
      read.direction !== "outgoing"
    )
      return emptyBranch(request);
    return response(request, {
      ...read,
      subject: { kind: "record", record_key: subject.record_key },
      page: {
        links: [],
        dependents: [],
        decisions: {
          scheduled: {
            "Class feat slots": levels.map((level) => ({
              role: "decision",
              title: "Pick " + level,
              subject: { kind: "choice", key: "slot-" + level },
              witness: "choose-" + level,
              offer_maximum: level,
            })),
          },
        },
      },
    });
  });
  const graph = runGraph(graphRoot());
  const current = () => graph.result.current;
  const commit = vi.fn();
  try {
    await waitFor(() => expect(current().frame).toBeDefined());
    const id = current().selected;
    act(() => current().setDemand({ id }));
    const source = () => current().quick!;
    const section = () =>
      source()
        .sections.get("down")!
        .find((s) => s.title === "Class feat slots")!;
    await waitFor(() => expect(source().complete.has(section().key)).toBe(true));
    function batch(picks?: number[]) {
      const additions = section().rows.flatMap((row) => {
        if (!("choice" in row) || row.connector || row.represented || row.via)
          return [];
        if (picks && !picks.includes(row.choice.item.offerMaximum!)) return [];
        return [{ row, direction: "down" as const }];
      });
      return {
        additions,
        kind: "add-rows" as const,
        id,
        owner: source().owner,
      };
    }
    const first = batch([2, 8, 10]);
    expect(first.additions).toHaveLength(3);
    const layout =
      current().frame!.orientation === "top-down" ? "left-to-right" : "top-down";
    // An orientation change is queued before the add. It must not make
    // otherwise current choices stale, or consume an Undo step.
    act(() => {
      current().requestLayout(layout);
      current().operate(first, commit);
    });
    await waitFor(() => expect(current().frame?.canvas.items.size).toBe(4));
    expect(current().frame?.orientation).toBe(layout);
    const before = current().frame;
    expect(section().rows).toHaveLength(11);
    const rest = batch();
    expect(rest.additions).toHaveLength(8);
    act(() => {
      current().operate(rest, commit);
      current().operate(rest, commit);
    });
    await waitFor(() => expect(current().frame?.canvas.items.size).toBe(12));
    expect(commit).toHaveBeenCalledTimes(2);
    expect(batch().additions).toHaveLength(0);
    const full = current().frame;
    const nodes = ["choice:slot-2", "choice:slot-2", "choice:slot-10"];
    const cut = planRemoval(before!, {
      kind: "remove-selection",
      id: nodes[0],
      nodes,
    })!;
    act(() => current().operate(cut, commit));
    await waitFor(() => expect(current().batchPending).toBe(false));
    expect(current().frame).toBe(full);
    act(() => current().undo!());
    await waitFor(() => expect(current().frame).toStrictEqual(before));
    act(() => current().operate(cut, commit));
    await waitFor(() => expect(current().frame?.canvas.items.size).toBe(2));
    expect(current().frame?.canvas.items.has("choice:slot-8")).toBe(true);
    act(() => current().undo!());
    await waitFor(() => expect(current().frame).toStrictEqual(before));
  } finally {
    graph.close();
  }
});

it.each(["queued", "retry", "retained"])(
  "checks the shown stack again across same-version reflow (%s)",
  async (scenario) => {
    getProgression.mockImplementation(emptyBranch);
    const graph = runGraph(graphRoot());
    const current = () => graph.result.current;
    const real = arrangement.arrangeDrawing;
    const place = vi.spyOn(arrangement, "arrangeDrawing");
    try {
      await waitFor(() => expect(current().frame).toBeDefined());
      const id = current().selected;
      act(() => {
        for (const n of [1, 2, 3])
          current().operate(
            {
              kind: "add",
              id,
              direction: "down",
              choice: offer(id, rootNavigation("feats:OptionRecord000" + n)),
            },
            () => {},
          );
      });
      await waitFor(() => expect(current().frame?.canvas.items.size).toBe(4));
      const before = current().frame!;
      const stem = before.layout.edges[0];
      const cut = planRemoval(before, groupRemoval(before, stem.target)!)!;
      const commit = vi.fn();
      const remove = () => current().operate(cut, commit);
      let run = remove;
      if (scenario === "retry") {
        place.mockResolvedValueOnce(undefined);
        act(remove);
        await waitFor(() =>
          expect(current().lastFailure?.error).toBeInstanceOf(GraphClearanceError),
        );
        run = (current().lastFailure!.error as GraphClearanceError).retry!;
      }
      // Give the real arrangement a viewport large enough to dissolve the
      // stack and the individual sizes normally supplied by the DOM batch.
      if (scenario !== "retained")
        place.mockImplementationOnce((g, sizes, opts) => {
          const measured = new Map(sizes);
          for (const member of stem.group!.members)
            measured.set(member.id, { width: 160, height: 50 });
          measured.set(stem.target, { ...sizes.get(stem.target)!, shapes: [] });
          return real(g, measured, {
            ...opts,
            viewport: { width: 1400, height: 1100 },
          });
        });
      act(() => {
        current().requestLayout();
        if (scenario !== "retry") run();
      });
      await waitFor(() =>
        expect(current().frame?.layoutRevision).not.toBe(before.layoutRevision),
      );
      if (scenario === "retry") act(run);
      await waitFor(() => expect(current().batchPending).toBe(false));
      if (scenario === "retained") {
        expect(commit).toHaveBeenCalledTimes(1);
        expect(current().frame?.canvas.items.size).toBe(1);
      } else {
        expect(commit).not.toHaveBeenCalled();
        expect(current().frame?.version).toBe(before.version);
        expect(current().frame?.layout.nodes).toHaveLength(4);
      }
    } finally {
      place.mockRestore();
      graph.close();
    }
  },
);

it.each(["selection", "reflow", "retry", "new jump"])(
  "keeps the full drawing until an isolated branch can commit (%s)",
  async (interrupt) => {
    getProgression.mockImplementation(emptyBranch);
    const graph = runGraph(graphRoot());
    const current = () => graph.result.current;
    const place = vi.spyOn(arrangement, "arrangeDrawing");
    const gate = deferred<void>();
    try {
      await waitFor(() => expect(current().frame).toBeDefined());
      const root = current().selected;
      const leaves = [1, 2].map((n) => rootNavigation("feats:OptionRecord000" + n));
      act(() => {
        for (const leaf of leaves)
          current().operate(
            { kind: "add", id: root, direction: "down", choice: offer(root, leaf) },
            () => {},
          );
      });
      await waitFor(() => expect(current().frame?.canvas.items.size).toBe(3));
      const before = current().frame!;
      const [first, second] = leaves.map((leaf) => "record:" + leaf.record_key);
      const center = { x: 40, y: 50, zoom: 1 };
      const commit = vi.fn();
      const start = (id: string) => current().jump({ id, anchor: id }, center, commit);
      place.mockClear().mockImplementationOnce(async () => {
        await gate.promise;
        return undefined;
      });
      act(() => start(first));
      await waitFor(() => expect(place).toHaveBeenCalledTimes(1));
      expect(current().frame).toBe(before);
      expect(current().selected).toBe(root);
      expect(current().jumpStatus?.pending).toBe(true);
      act(() => {
        if (interrupt === "selection") current().select(second);
        if (interrupt === "reflow") current().requestLayout();
        if (interrupt === "new jump") start(second);
        gate.resolve();
      });
      if (interrupt === "retry") {
        await waitFor(() => expect(current().jumpStatus?.retry).toBeDefined());
        expect(current().frame).toBe(before);
        expect(commit).not.toHaveBeenCalled();
        act(() => current().jumpStatus!.retry!());
      }
      if (interrupt === "selection" || interrupt === "reflow") {
        if (interrupt === "reflow")
          await waitFor(() => expect(current().frame?.reflowRevision).toBeDefined());
        else await waitFor(() => expect(current().selected).toBe(second));
        expect(current().jumpStatus).toBeUndefined();
        expect(commit).not.toHaveBeenCalled();
        expect(current().frame?.branch).toBeUndefined();
      } else {
        const anchor = interrupt === "retry" ? first : second;
        await waitFor(() => expect(current().frame?.branch?.anchor).toBe(anchor));
        expect(current().selected).toBe(anchor);
        expect(current().frame!.branch!.shown.items.size).toBe(2);
        expect(commit).toHaveBeenCalledTimes(1);
      }
      expect(current().frame?.version).toBe(before.version);
      expect(current().frame?.canvas.items.size).toBe(3);
      act(() => current().undo!());
      await waitFor(() => expect(current().frame?.canvas.items.size).toBe(2));
    } finally {
      gate.resolve();
      place.mockRestore();
      graph.close();
    }
  },
);

it.each(["add", "reflow", "previous"])(
  "validates a branch jump after work ahead of it in the queue (%s)",
  async (scenario) => {
    getProgression.mockImplementation(emptyBranch);
    const graph = runGraph(graphRoot());
    const current = () => graph.result.current;
    const real = arrangement.arrangeDrawing;
    const place = vi.spyOn(arrangement, "arrangeDrawing");
    const gate = deferred<void>();
    try {
      await waitFor(() => expect(current().frame).toBeDefined());
      const root = current().selected;
      const leaf = (n: number) => rootNavigation("feats:OptionRecord000" + n);
      const add = (id: string, n: number) =>
        current().operate(
          { kind: "add", id, direction: "down", choice: offer(id, leaf(n)) },
          () => {},
        );
      act(() => {
        add(root, 1);
        add(root, 2);
      });
      await waitFor(() => expect(current().frame?.canvas.items.size).toBe(3));
      const first = "record:" + leaf(1).record_key;
      const center = { x: 40, y: 50, zoom: 1 };
      act(() => current().jump({ id: first, anchor: first }, center, vi.fn()));
      await waitFor(() => expect(current().frame?.branch?.anchor).toBe(first));
      const before = current().frame!;
      const entered = deferred<void>();
      place.mockImplementationOnce(async (...args) => {
        entered.resolve();
        await gate.promise;
        return real(...args);
      });
      act(() => {
        if (scenario === "reflow") current().requestLayout();
        else add(first, 3);
      });
      await entered.promise;
      const commit = vi.fn();
      act(() =>
        current().jump(
          scenario === "previous"
            ? { id: root, previous: { selected: root, center } }
            : {
                id: root,
                anchor: root,
                from: { id: first, direction: "up", projected: true },
              },
          center,
          commit,
        ),
      );
      expect(current().frame).toBe(before);
      gate.resolve();
      await waitFor(() => expect(current().frame).not.toBe(before));
      await waitFor(() => expect(current().jumpStatus).toBeUndefined());
      expect(current().frame?.canvas.items.size).toBe(scenario === "reflow" ? 3 : 4);
      if (scenario === "previous") {
        expect(commit).not.toHaveBeenCalled();
        expect(current().frame?.branch?.anchor).toBe(first);
      } else {
        await waitFor(() => expect(current().frame?.branch?.anchor).toBe(root));
        expect(current().selected).toBe(root);
        expect(commit).toHaveBeenCalledExactlyOnceWith(
          expect.objectContaining({ selected: first, anchor: first }),
          expect.any(Symbol),
          current().frame!.reflowRevision ?? current().frame!.version,
        );
      }
    } finally {
      gate.resolve();
      place.mockRestore();
      graph.close();
    }
  },
);
