import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from "react";
import type { RecordDetailView } from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  referenceQueryMeta,
} from "../queries/referenceQueries";
import type { GraphCamera } from "./progressionGraphCamera";
import { progressionConnectorsAreClear } from "./progressionGraphConnectors";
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
  graphItemId,
  graphSubject,
  startGraph,
  type GraphBranchPage,
  type GraphContents,
  type GraphDirection,
  type GraphItem,
  type GraphModel,
} from "./progressionGraphModel";
import {
  orientGraphLayout,
  readGraphOrientation,
  rememberGraphOrientation,
  sizeForGraphLayout,
  type GraphOrientation,
} from "./progressionGraphOrientation";
import { progressionQuery, type ProgressionOverview } from "./recordExploreQueries";

export type GraphAction = GraphDirection | "collapse-up" | "collapse-down" | "hide";
export type Operation = { status: "pending" } | { status: "failed"; error: Error };
export type BranchStatus =
  | { status: "ready" | "exhausted" | "pending" | "checking" }
  | { status: "failed"; error: Error; confirmed: boolean };

type Frame = {
  version: symbol;
  layoutRevision?: symbol;
  orientation: GraphOrientation;
  graph: GraphModel;
  contents: GraphContents;
  canvas: GraphContents;
  layout: GraphLayout;
  logicalLayout: GraphLayout;
};
type SavedView = {
  frame?: Frame;
  selected?: string;
  connectorId?: string;
  camera?: GraphCamera;
  staleError?: Error;
};
type Attachment = {
  queue: Promise<void>;
  requests: Map<string, { token: symbol; expanding: boolean }>;
  probing: Set<string>;
  layoutToken?: symbol;
  stale: boolean;
};
export class GraphClearanceError extends Error {}
type LayoutRequest = {
  orientation?: GraphOrientation;
  status: "pending" | "failed";
};
type BranchRead = Extract<
  ReturnType<typeof branchPageSource>,
  { kind: "query" }
>["read"];
const recordBranchFamilies = ["requirements", "paths", "graph"] as const;
const subjectBranchFamilies = ["graph"] as const;
type BranchFamily = (typeof recordBranchFamilies)[number];

function branchFamilies(item: GraphItem) {
  return item.kind === "record" ? recordBranchFamilies : subjectBranchFamilies;
}
const initialView: SavedView = {};
const idle: ReadonlyMap<string, Operation> = new Map();
const concurrentReads = 3;

function actionKey(id: string, action: GraphAction) {
  return JSON.stringify([id, action]);
}

function asError(error: unknown) {
  return error instanceof Error ? error : new Error("Unable to update progression.");
}

function continuation(result: GraphBranchPage, offset: number) {
  const next = result.kind === "prerequisites" ? undefined : result.page.next_offset;
  if (next != null && next <= offset)
    throw new Error("Invalid dependent page continuation.");
  return next;
}

function branchFamilySatisfied(
  graph: GraphModel,
  id: string,
  direction: GraphDirection,
  family: BranchFamily,
) {
  return family === "requirements" && direction === "up" && graph.requirements.has(id);
}

function branchPageSource(
  overview: ProgressionOverview,
  item: GraphItem,
  direction: GraphDirection,
  offset: number,
  family: BranchFamily,
) {
  const subject = graphSubject(item)!;
  const recordKey =
    subject.kind === "record"
      ? subject.record_key
      : overview.record.navigation.record_key;
  if (
    family === "requirements" &&
    offset === 0 &&
    recordKey === overview.record.navigation.record_key
  ) {
    const page: GraphBranchPage =
      direction === "up"
        ? { kind: "prerequisites", prerequisites: overview.result.prerequisites }
        : { kind: "required_by", page: overview.result.required_by };
    return { kind: "overview", page } as const;
  }
  const read = progressionQuery(
    recordKey,
    overview.artifact_generation,
    family === "graph"
      ? {
          kind: "graph",
          subject,
          direction: direction === "up" ? "incoming" : "outgoing",
          offset,
        }
      : family === "paths"
        ? {
            kind: "paths",
            direction: direction === "up" ? "incoming" : "outgoing",
            offset,
          }
        : direction === "up"
          ? { kind: "prerequisites" }
          : { kind: "required_by", offset },
  );
  return { kind: "query", read } as const;
}

function branchReadDispatch(client: QueryClient, read: BranchRead) {
  const state = client.getQueryState(read.queryKey);
  const mismatch = isArtifactGenerationChanged(state?.error);
  return {
    options: mismatch ? { ...read, staleTime: 0 } : read,
    canProbe: state?.status !== "error" || mismatch,
  };
}

function checkBranch(
  frame: Frame,
  id: string,
  item: GraphItem,
  direction: GraphDirection,
  client: QueryClient,
  overview: ProgressionOverview,
  family: BranchFamily,
): { branch: BranchStatus; read?: BranchRead } {
  if (!graphSubject(item) || branchFamilySatisfied(frame.graph, id, direction, family))
    return { branch: { status: "exhausted" } };
  let offset = 0;
  for (;;) {
    const source = branchPageSource(overview, item, direction, offset, family);
    let page: GraphBranchPage;
    if (source.kind === "overview") {
      page = source.page;
    } else {
      const { read } = source;
      const query = client.getQueryState(read.queryKey);
      if (isArtifactGenerationChanged(query?.error))
        return { branch: { status: "checking" }, read };
      if (!query?.data) {
        if (query?.status === "error" && query.fetchStatus !== "fetching")
          return {
            branch: { status: "failed", error: asError(query.error), confirmed: false },
          };
        return { branch: { status: "checking" }, read };
      }
      page = query.data.result;
    }
    if (!branchAdditions(frame.graph, item, page).next().done)
      return { branch: { status: "ready" } };
    try {
      const next = continuation(page, offset);
      if (next == null) return { branch: { status: "exhausted" } };
      offset = next;
    } catch (error) {
      return { branch: { status: "failed", error: asError(error), confirmed: false } };
    }
  }
}

function combineBranchStatus(...branches: BranchStatus[]) {
  for (const status of ["ready", "failed", "checking"] as const) {
    const branch = branches.find((candidate) => candidate.status === status);
    if (branch) return branch;
  }
  return { status: "exhausted" } as const;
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

async function arrange(
  graph: GraphModel,
  surface: HTMLElement,
  orientation: GraphOrientation,
  current?: Frame,
  id?: string,
  change?: LayoutChange,
): Promise<Frame | undefined> {
  const contents = graphContents(graph);
  const canvas = canvasProgression(contents);
  const sizes = sizeForGraphLayout(
    await measureProgressionCards(canvas, surface),
    orientation,
  );
  const anchor = id && canvas.items.has(id) ? id : graph.anchor;
  const previous =
    current?.orientation === orientation ? current.logicalLayout : undefined;
  async function candidate(placement?: LayoutChange) {
    const logicalLayout = await layoutProgression(
      canvas,
      sizes,
      previous,
      anchor,
      placement,
    );
    if (progressionConnectorsAreClear(logicalLayout))
      return {
        version: Symbol(),
        layoutRevision: current?.layoutRevision,
        orientation,
        graph,
        contents,
        canvas,
        layout: orientGraphLayout(logicalLayout, orientation),
        logicalLayout,
      };
  }
  const local = await candidate(change);
  if (local || !previous || change === "hide") return local;
  return candidate("reflow");
}

/** The committed view survives the visit; requests and queued commits belong to the attachment. */
export function useProgressionGraph(
  detail: RecordDetailView,
  overview: ProgressionOverview,
  incoming: Extract<GraphBranchPage, { kind: "paths" }> | undefined,
  visit: string,
  surface: RefObject<HTMLDivElement | null>,
) {
  const client = useQueryClient();
  const generation = detail.artifact_generation;
  const root = recordId(detail.selected);
  const key = useMemo(
    () => ["progression-graph", "paths", generation, detail.selected, visit],
    [detail.selected, generation, visit],
  );
  const { data: saved } = useQuery({
    queryKey: key,
    queryFn: (): SavedView => initialView,
    initialData: initialView,
    enabled: false,
    meta: referenceQueryMeta,
  });
  const { frame, staleError } = saved;
  const selected = saved.selected ?? root;
  const connector = saved.connectorId
    ? frame?.layout.edges.find(({ id }) => id === saved.connectorId)
    : undefined;
  const currentCamera = useRef(saved.camera);
  const attachment = useRef<Attachment | undefined>(undefined);
  const [cacheVersion, refreshCache] = useState(0);
  const [visible, setVisible] = useState<string[]>([]);
  const [operations, setOperations] = useState(idle);
  const [initialError, setInitialError] = useState<Error>();
  const [preferredOrientation] = useState(readGraphOrientation);
  const [layoutRequest, setLayoutRequest] = useState<LayoutRequest>();
  const initialGraph = useMemo(() => {
    const graph = startGraph(
      overview.record.navigation,
      overview.result.prerequisites,
      detail.record.title,
      detail.record.level ?? undefined,
    );
    return incoming
      ? (expandGraphBranch(graph, graph.nodes.get(graph.anchor)!, [incoming]) ?? graph)
      : graph;
  }, [overview, incoming, detail.record.title, detail.record.level]);

  useLayoutEffect(() => {
    const owner: Attachment = {
      queue: Promise.resolve(),
      requests: new Map(),
      probing: new Set(),
      stale: !!client.getQueryData<SavedView>(key)?.staleError,
    };
    attachment.current = owner;
    return () => {
      attachment.current = undefined;
      owner.requests.clear();
      setOperations(idle);
      if (currentCamera.current) {
        client.setQueryData<SavedView>(key, (old) => ({
          ...old,
          camera: currentCamera.current,
        }));
      }
    };
  }, [client, key]);

  const invalidate = useCallback(
    (owner: Attachment, error: unknown) => {
      if (attachment.current !== owner || !isArtifactGenerationChanged(error)) return;
      if (owner.stale) return;
      owner.stale = true;
      owner.requests.clear();
      setOperations(idle);
      client.setQueryData<SavedView>(key, (old) => ({
        ...old,
        staleError: asError(error),
      }));
    },
    [client, key],
  );

  useEffect(() => {
    const owner = attachment.current;
    if (!owner || owner.stale || client.getQueryData<SavedView>(key)?.frame) return;
    let live = true;
    const host = surface.current ?? document.body;
    void Promise.all([
      arrange(initialGraph, host, preferredOrientation),
      waitForWidth(host),
    ]).then(
      ([frame]) => {
        if (!live || owner.stale || owner.layoutToken || attachment.current !== owner)
          return;
        if (frame) client.setQueryData<SavedView>(key, (old) => ({ ...old, frame }));
        else setInitialError(new GraphClearanceError());
      },
      (error: unknown) => {
        if (live && !owner.stale && !owner.layoutToken) setInitialError(asError(error));
      },
    );
    return () => {
      live = false;
    };
  }, [client, initialGraph, key, preferredOrientation, surface]);

  const { branches, reads } = useMemo(() => {
    const branches = new Map<string, Map<GraphDirection, BranchStatus>>();
    const reads = new Map<string, BranchRead>();
    if (!frame || staleError) return { branches, reads, cacheVersion };
    const priority = new Set([selected, ...visible]);
    for (const id of new Set([...priority, ...frame.canvas.items.keys()])) {
      const item = frame.canvas.items.get(id);
      if (!item || !graphSubject(item)) continue;
      const statuses = new Map<GraphDirection, BranchStatus>();
      branches.set(id, statuses);
      for (const direction of graphDirections) {
        const operation = operations.get(actionKey(id, direction));
        if (operation?.status === "pending") {
          statuses.set(direction, operation);
          continue;
        }
        const candidates = branchFamilies(item).map((family) =>
          checkBranch(frame, id, item, direction, client, overview, family),
        );
        const branch = combineBranchStatus(...candidates.map(({ branch }) => branch));
        if (operation?.status === "failed" && branch.status !== "exhausted") {
          statuses.set(direction, { ...operation, confirmed: true });
        } else {
          statuses.set(direction, branch);
          if (priority.has(id))
            for (const { read } of candidates)
              if (read) reads.set(JSON.stringify(read.queryKey), read);
        }
      }
    }
    return { branches, reads, cacheVersion };
  }, [
    cacheVersion,
    client,
    frame,
    operations,
    overview,
    selected,
    staleError,
    visible,
  ]);

  useEffect(() => {
    const owner = attachment.current;
    if (!owner || owner.stale) return;
    for (const [id, read] of reads) {
      if (owner.probing.size >= concurrentReads) break;
      if (owner.probing.has(id)) continue;
      const { options, canProbe } = branchReadDispatch(client, read);
      if (!canProbe) continue;
      owner.probing.add(id);
      void client
        .fetchQuery(options)
        .catch((error: unknown) => invalidate(owner, error))
        .finally(() => {
          owner.probing.delete(id);
          if (attachment.current === owner && !owner.stale)
            refreshCache((value) => value + 1);
        });
    }
  }, [client, invalidate, reads]);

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
    client.setQueryData<SavedView>(key, (old) => ({
      ...old,
      selected: id,
      connectorId: undefined,
    }));
  }

  function selectConnector(id?: string) {
    client.setQueryData<SavedView>(key, (old) => {
      if (!old || (id && !old.frame?.layout.edges.some((edge) => edge.id === id)))
        return old;
      return { ...old, connectorId: id };
    });
  }

  function updateCamera(camera: GraphCamera, settled: boolean) {
    currentCamera.current = camera;
    if (settled) client.setQueryData<SavedView>(key, (old) => ({ ...old, camera }));
  }

  function requestLayout(orientation?: GraphOrientation) {
    const owner = attachment.current;
    if (!owner || owner.stale) return;
    const token = Symbol();
    owner.layoutToken = token;
    const valid = () =>
      attachment.current === owner && !owner.stale && owner.layoutToken === token;
    const committed = client.getQueryData<SavedView>(key)?.frame;
    if (orientation && committed?.orientation === orientation) {
      setLayoutRequest(undefined);
      return;
    }

    setLayoutRequest({ orientation, status: "pending" });
    const commit = owner.queue.then(async () => {
      if (!valid()) return;
      const before = client.getQueryData<SavedView>(key)?.frame;
      const host = surface.current ?? document.body;
      const [next] = await Promise.all([
        arrange(
          before?.graph ?? initialGraph,
          host,
          orientation ?? before?.orientation ?? preferredOrientation,
        ),
        before ? undefined : waitForWidth(host),
      ]);
      if (!valid()) return;
      if (!next) throw new GraphClearanceError();
      client.setQueryData<SavedView>(key, (old) => ({
        ...old,
        frame: { ...next, layoutRevision: token },
      }));
      if (orientation) rememberGraphOrientation(orientation);
      setInitialError(undefined);
      setLayoutRequest(undefined);
    });
    owner.queue = commit.catch(() => {
      if (valid()) setLayoutRequest({ orientation, status: "failed" });
    });
  }

  function operate(
    id: string,
    action: GraphAction,
    beforeCommit: (before: Frame, after: Frame) => void,
  ) {
    const attached = attachment.current;
    const current = client.getQueryData<SavedView>(key)?.frame;
    const item = current?.canvas.items.get(id);
    const operation = actionKey(id, action);
    if (!attached || attached.stale || !item || attached.requests.has(operation))
      return;
    const owner = attached;
    const direction = action === "up" || action === "down" ? action : undefined;
    if (direction && !graphSubject(item)) return;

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
      attachment.current === owner &&
      !owner.stale &&
      owner.requests.get(operation)?.token === token;

    async function run() {
      const pages: GraphBranchPage[] = [];
      let readFailure: Error | undefined;
      if (direction && current && item) {
        let graph = current.graph;
        for (const family of branchFamilies(item)) {
          if (branchFamilySatisfied(graph, id, direction, family)) continue;
          const visible = graphContents(graph).items;
          const added: GraphBranchPage[] = [];
          let offset = 0;
          try {
            while (valid()) {
              const source = branchPageSource(
                overview,
                item,
                direction,
                offset,
                family,
              );
              const page =
                source.kind === "overview"
                  ? source.page
                  : (
                      await client.fetchQuery(
                        branchReadDispatch(client, source.read).options,
                      )
                    ).result;
              if (!valid()) break;
              const additions = [...branchAdditions(graph, item, page)];
              if (additions.length) added.push(page);
              // Existing cards can gain more witnesses without growing the canvas.
              // Limit new access cards to one page per expansion.
              if (
                family !== "requirements" &&
                additions.some(({ item }) => !visible.has(graphItemId(item)!))
              )
                break;
              const next = continuation(page, offset);
              if (next == null) break;
              offset = next;
            }
          } catch (error) {
            invalidate(owner, error);
            if (!valid()) return;
            readFailure ??= asError(error);
          }
          graph = expandGraphBranch(graph, item, added) ?? graph;
          pages.push(...added);
        }
      }
      if (!owner || !valid()) return;

      const commit = owner.queue.then(async () => {
        if (!valid()) return;
        const frame = client.getQueryData<SavedView>(key)?.frame;
        const target = frame?.canvas.items.get(id);
        if (!frame || !target) return;
        const graph = direction
          ? expandGraphBranch(frame.graph, target, pages)
          : prune(frame, id, action);
        if (!graph) return;
        const next = await arrange(
          graph,
          surface.current ?? document.body,
          frame.orientation,
          frame,
          id,
          direction ?? (action === "hide" ? "hide" : "collapse"),
        );
        if (!valid()) return;
        if (!next) throw new GraphClearanceError();
        beforeCommit(frame, next);
        client.setQueryData<SavedView>(key, (old) => {
          const selected = old?.selected ?? root;
          return {
            ...old,
            frame: next,
            selected: next.canvas.items.has(selected)
              ? selected
              : next.canvas.items.has(id)
                ? id
                : graph.anchor,
            connectorId: next.layout.edges.some((edge) => edge.id === old?.connectorId)
              ? old?.connectorId
              : undefined,
          };
        });
      });
      owner.queue = commit.catch(() => undefined);
      await commit;
      if (readFailure) throw readFailure;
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
    connector,
    selectConnector,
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
    staleError,
    orientation: frame?.orientation ?? preferredOrientation,
    layoutRequest,
    requestLayout,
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
