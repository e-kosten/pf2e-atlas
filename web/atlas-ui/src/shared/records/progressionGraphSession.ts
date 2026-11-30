import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useLocation } from "@tanstack/react-router";
import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from "react";
import type { ProgressionView, RecordDetailView } from "../../generated/atlas";
import { referenceQueryMeta } from "../queries/referenceQueries";
import type { GraphViewport } from "./ProgressionGraphCanvas";
import { measureProgressionCards } from "./progressionGraphCards";
import {
  layoutProgression,
  type GraphLayout,
  type LayoutChange,
} from "./progressionGraphLayout";
import {
  branchAdditions,
  canvasProgression,
  collapseGraphBranch,
  expandGraphBranch,
  graphContents,
  graphDirections,
  hideOtherBranches,
  recordId,
  startGraph,
  type GraphContents,
  type GraphDirection,
  type GraphItem,
  type GraphModel,
} from "./progressionGraphModel";
import { progressionQuery } from "./recordExploreQueries";

export type GraphAction = GraphDirection | "collapse-up" | "collapse-down" | "hide";
export type Operation = { status: "pending" } | { status: "failed"; error: Error };
export type BranchStatus =
  | { status: "ready" | "exhausted" | "pending" | "checking" }
  | { status: "failed"; error: Error; confirmed: boolean };

type Frame = {
  graph: GraphModel;
  contents: GraphContents;
  canvas: GraphContents;
  layout: GraphLayout;
  atlasLayout?: GraphLayout;
  routerStatus?:
    "libavoid" | "clearance" | "unavailable" | "repair" | "reflow" | "retained";
  repaired?: number;
};
type SavedView = { frame?: Frame; selected?: string; viewport?: GraphViewport };
type Attachment = {
  queue: Promise<void>;
  requests: Map<string, { token: symbol; expanding: boolean }>;
};
type BranchRead = ReturnType<typeof progressionQuery>;
const initialView: SavedView = {};
const idle: ReadonlyMap<string, Operation> = new Map();
const concurrentReads = 3;

function actionKey(id: string, action: GraphAction) {
  return JSON.stringify([id, action]);
}

function asError(error: unknown) {
  return error instanceof Error ? error : new Error("Unable to update progression.");
}

function continuation(page: ProgressionView, offset?: number) {
  const next = page.required_by.next_offset;
  if (next != null && next <= (offset ?? 0))
    throw new Error("Invalid dependent page continuation.");
  return next;
}

function checkBranch(
  frame: Frame,
  id: string,
  item: GraphItem,
  direction: GraphDirection,
  client: QueryClient,
  generation: string,
): { branch: BranchStatus; read?: BranchRead } {
  if (!item.navigation || (direction === "up" && frame.graph.requirements.has(id)))
    return { branch: { status: "exhausted" } };
  let offset: number | undefined;
  for (;;) {
    const read = progressionQuery(item.navigation, generation, offset);
    const page = client.getQueryData(read.queryKey);
    if (!page) {
      const query = client.getQueryState(read.queryKey);
      if (query?.status === "error" && query.fetchStatus !== "fetching")
        return {
          branch: { status: "failed", error: asError(query.error), confirmed: false },
        };
      return { branch: { status: "checking" }, read };
    }
    if (!branchAdditions(frame.graph, item, direction, page).next().done)
      return { branch: { status: "ready" } };
    try {
      const next = direction === "down" ? continuation(page, offset) : undefined;
      if (next == null) return { branch: { status: "exhausted" } };
      offset = next;
    } catch (error) {
      return { branch: { status: "failed", error: asError(error), confirmed: false } };
    }
  }
}

function foldDirection(action: GraphAction) {
  if (action === "collapse-up") return "up";
  if (action === "collapse-down") return "down";
}

function prune(frame: Frame, id: string, action: GraphAction) {
  const { graph, contents, canvas } = frame;
  const direction = foldDirection(action);
  if (direction) return collapseGraphBranch(graph, id, direction, contents, canvas);
  if (action === "hide") return hideOtherBranches(graph, id, contents, canvas);
}

type RoutingTrial = "libavoid" | "repair" | undefined;

async function arrange(
  graph: GraphModel,
  surface: HTMLElement,
  current?: Frame,
  id?: string,
  change?: LayoutChange,
  trial?: RoutingTrial,
): Promise<Frame> {
  const contents = graphContents(graph);
  const canvas = canvasProgression(contents);
  const sizes = await measureProgressionCards(canvas, surface);
  const anchor = id && canvas.items.has(id) ? id : graph.anchor;
  const previous = current?.atlasLayout ?? current?.layout;
  const layout = await layoutProgression(canvas, sizes, previous, anchor, change);
  const frame = { graph, contents, canvas, layout };
  if (import.meta.env.DEV && trial === "repair") {
    const router = await import("./progressionGraphConnectorRepair").catch(
      () => undefined,
    );
    const result = await router
      ?.repairProgressionConnectors(layout)
      .catch(() => undefined);
    if (result?.status === "repair") {
      return {
        ...frame,
        atlasLayout: layout,
        layout: result.layout,
        routerStatus: "repair",
        repaired: result.repaired,
      };
    }
    // The same anchor and camera apply to the wider reflow. An initial or Hide
    // layout already used a fresh ELK placement.
    if (router && result && previous && change !== "hide") {
      const reflow = await layoutProgression(canvas, sizes, previous, anchor, "reflow")
        .then(async (layout) => ({
          layout,
          result: await router.repairProgressionConnectors(layout),
        }))
        .catch(() => undefined);
      if (reflow?.result.status === "repair") {
        return {
          ...frame,
          atlasLayout: reflow.layout,
          layout: reflow.result.layout,
          routerStatus: "reflow",
        };
      }
    }
    if (current) return { ...current, routerStatus: "retained" };
    return { ...frame, routerStatus: result?.status ?? "unavailable" };
  }
  if (import.meta.env.DEV && trial === "libavoid") {
    const result = await import("./progressionGraphLibavoidPreview")
      .then(({ routeLibavoidPreview }) => routeLibavoidPreview(layout))
      .catch(() => undefined);
    if (result) {
      return {
        ...frame,
        atlasLayout: layout,
        layout: result.layout,
        routerStatus: result.status === "libavoid" ? "libavoid" : result.reason,
      };
    }
    return { ...frame, routerStatus: "unavailable" };
  }
  return frame;
}

/** The committed view survives the visit; requests and queued commits belong to the attachment. */
export function useProgressionGraph(
  detail: RecordDetailView,
  overview: ProgressionView,
  visit: string,
  surface: RefObject<HTMLDivElement | null>,
) {
  const client = useQueryClient();
  const trial = useLocation({
    select: ({ searchStr }): RoutingTrial => {
      if (!import.meta.env.DEV) return;
      const mode = new URLSearchParams(searchStr).get("graph_router");
      return mode === "libavoid" || mode === "repair" ? mode : undefined;
    },
  });
  const generation = detail.artifact_generation;
  const root = recordId(detail.selected);
  const key = useMemo(
    () => [
      "progression-graph",
      "expressions",
      generation,
      detail.selected,
      visit,
      trial,
    ],
    [detail.selected, generation, visit, trial],
  );
  const { data: saved } = useQuery({
    queryKey: key,
    queryFn: (): SavedView => initialView,
    initialData: initialView,
    enabled: false,
    meta: referenceQueryMeta,
  });
  const { frame } = saved;
  const selected = saved.selected ?? root;
  const currentCamera = useRef(saved.viewport);
  const attachment = useRef<Attachment | undefined>(undefined);
  const probing = useRef(new Set<string>());
  const [cacheVersion, refreshCache] = useState(0);
  const [visible, setVisible] = useState<string[]>([]);
  const [operations, setOperations] = useState(idle);
  const [initialError, setInitialError] = useState<Error>();
  const [attempt, setAttempt] = useState(0);

  useLayoutEffect(() => {
    const owner: Attachment = { queue: Promise.resolve(), requests: new Map() };
    attachment.current = owner;
    return () => {
      attachment.current = undefined;
      owner.requests.clear();
      setOperations(idle);
      if (currentCamera.current) {
        client.setQueryData<SavedView>(key, (old) => ({
          ...old,
          viewport: currentCamera.current,
        }));
      }
    };
  }, [client, key]);

  useEffect(() => {
    if (client.getQueryData<SavedView>(key)?.frame) return;
    let live = true;
    const host = surface.current ?? document.body;
    const graph = startGraph(
      overview,
      detail.record.title,
      detail.record.level ?? undefined,
    );
    void Promise.all([
      arrange(graph, host, undefined, undefined, undefined, trial),
      waitForWidth(host),
    ]).then(
      ([frame]) => {
        if (live) client.setQueryData<SavedView>(key, (old) => ({ ...old, frame }));
      },
      (error: unknown) => {
        if (live) setInitialError(asError(error));
      },
    );
    return () => {
      live = false;
    };
  }, [attempt, client, detail.record, key, overview, surface, trial]);

  const { branches, reads } = useMemo(() => {
    const branches = new Map<string, Map<GraphDirection, BranchStatus>>();
    const reads = new Map<string, BranchRead>();
    if (!frame) return { branches, reads, cacheVersion };
    const priority = new Set([selected, ...visible]);
    for (const id of new Set([...priority, ...frame.canvas.items.keys()])) {
      const item = frame.canvas.items.get(id);
      if (!item?.navigation) continue;
      const statuses = new Map<GraphDirection, BranchStatus>();
      branches.set(id, statuses);
      for (const direction of graphDirections) {
        const operation = operations.get(actionKey(id, direction));
        if (operation?.status === "pending") {
          statuses.set(direction, operation);
          continue;
        }
        const { branch, read } = checkBranch(
          frame,
          id,
          item,
          direction,
          client,
          generation,
        );
        if (operation?.status === "failed" && branch.status !== "exhausted") {
          statuses.set(direction, { ...operation, confirmed: true });
        } else {
          statuses.set(direction, branch);
          if (read && priority.has(id)) reads.set(JSON.stringify(read.queryKey), read);
        }
      }
    }
    return { branches, reads, cacheVersion };
  }, [cacheVersion, client, frame, generation, operations, selected, visible]);

  useEffect(() => {
    for (const [id, read] of reads) {
      if (probing.current.size >= concurrentReads) break;
      if (probing.current.has(id)) continue;
      probing.current.add(id);
      void client
        .fetchQuery(read)
        .catch(() => undefined)
        .finally(() => {
          probing.current.delete(id);
          if (attachment.current) refreshCache((value) => value + 1);
        });
    }
  }, [client, reads]);

  const pruning = useMemo(() => {
    const actions = new Set<GraphAction>();
    if (frame) {
      for (const action of ["collapse-up", "collapse-down", "hide"] as const) {
        if (prune(frame, selected, action)) actions.add(action);
      }
    }
    return actions;
  }, [frame, selected]);

  function select(id: string) {
    client.setQueryData<SavedView>(key, (old) => ({ ...old, selected: id }));
  }

  function updateCamera(viewport: GraphViewport, settled: boolean) {
    currentCamera.current = viewport;
    if (settled) client.setQueryData<SavedView>(key, (old) => ({ ...old, viewport }));
  }

  function operate(id: string, action: GraphAction, beforeCommit: () => void) {
    const owner = attachment.current;
    const current = client.getQueryData<SavedView>(key)?.frame;
    const item = current?.canvas.items.get(id);
    const operation = actionKey(id, action);
    if (!owner || !item || owner.requests.has(operation)) return;
    const direction = action === "up" || action === "down" ? action : undefined;
    const navigation = item.navigation;
    if (direction && !navigation) return;

    const token = Symbol();
    const canceled: string[] = [];
    if (!direction) {
      for (const [key, request] of owner.requests) {
        if (!request.expanding) continue;
        owner.requests.delete(key);
        canceled.push(key);
      }
    }
    owner.requests.set(operation, { token, expanding: !!direction });
    setOperations((old) => {
      const next = new Map(old);
      for (const key of canceled) next.delete(key);
      return next.set(operation, { status: "pending" });
    });
    const valid = () =>
      attachment.current === owner && owner.requests.get(operation)?.token === token;

    async function run() {
      const pages: ProgressionView[] = [];
      if (navigation && direction) {
        let offset: number | undefined;
        while (valid()) {
          const page = await client.fetchQuery(
            progressionQuery(navigation, generation, offset),
          );
          pages.push(page);
          const next = direction === "down" ? continuation(page, offset) : undefined;
          if (next == null) break;
          offset = next;
        }
      }
      if (!owner || !valid()) return;

      const commit = owner.queue.then(async () => {
        if (!valid()) return;
        const frame = client.getQueryData<SavedView>(key)?.frame;
        const target = frame?.canvas.items.get(id);
        if (!frame || !target) return;
        const graph = direction
          ? expandGraphBranch(frame.graph, target, direction, pages)
          : prune(frame, id, action);
        if (!graph) return;
        const next = await arrange(
          graph,
          surface.current ?? document.body,
          frame,
          id,
          direction ?? (action === "hide" ? "hide" : "collapse"),
          trial,
        );
        if (!valid()) return;
        const selected = client.getQueryData<SavedView>(key)?.selected ?? root;
        const nextSelection = next.canvas.items.has(selected)
          ? selected
          : next.canvas.items.has(id)
            ? id
            : graph.anchor;
        if (!import.meta.env.DEV || next.routerStatus !== "retained") beforeCommit();
        client.setQueryData<SavedView>(key, (old) => ({
          ...old,
          frame: next,
          selected: nextSelection,
        }));
      });
      owner.queue = commit.catch(() => undefined);
      await commit;
    }

    void run().then(
      () => finish(),
      (error: unknown) => finish(asError(error)),
    );

    function finish(error?: Error) {
      if (!owner || !valid()) return;
      owner.requests.delete(operation);
      setOperations((old) => {
        const next = new Map(old);
        if (error) next.set(operation, { status: "failed", error });
        else next.delete(operation);
        return next;
      });
    }
  }

  return {
    frame,
    selected,
    select,
    branches,
    pruning,
    operation: (action: GraphAction) => operations.get(actionKey(selected, action)),
    setVisible: (ids: string[]) =>
      setVisible((old) =>
        ids.length === old.length && ids.every((id, index) => id === old[index])
          ? old
          : ids,
      ),
    getCamera: () => currentCamera.current,
    updateCamera,
    operate,
    initialError,
    retryInitial: () => {
      setInitialError(undefined);
      setAttempt((value) => value + 1);
    },
  };
}

function waitForWidth(surface: HTMLElement) {
  const frame = surface.closest(
    ".record-view__pane--document, .reference-reader--document .reference-reader__scroll > .detail-panel",
  );
  const widths = frame
    ?.getAnimations?.()
    .filter(
      (animation) =>
        "transitionProperty" in animation &&
        animation.transitionProperty === "max-width",
    );
  return Promise.allSettled(widths?.map(({ finished }) => finished) ?? []);
}
