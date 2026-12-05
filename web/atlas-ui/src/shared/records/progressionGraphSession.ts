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
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import type { GraphCamera } from "./progressionGraphCamera";
import { progressionConnectorsAreClear } from "./progressionGraphConnectors";
import { measureProgressionCards } from "./progressionGraphCards";
import {
  layoutProgression,
  type GraphLayout,
  type LayoutChange,
} from "./progressionGraphLayout";
import {
  addGraphChoices,
  branchChoices,
  choiceConnector,
  choiceConnectors,
  canvasProgression,
  collapseGraphBranch,
  expandGraphBranch,
  graphContents,
  graphDirections,
  hideOtherBranches,
  recordId,
  directPrerequisitePeers,
  graphSubject,
  isDirectPrerequisite,
  isSupersededOffer,
  startGraph,
  type GraphBranchPage,
  type GraphContents,
  type GraphChoice,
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
import { progressionVisitKey, progressionVisitQueryOptions } from "./progressionVisit";

export type GraphAction = GraphDirection | "collapse-up" | "collapse-down" | "hide";
export type Operation = { status: "pending" } | { status: "failed"; error: Error };
export type BranchStatus =
  | { status: "ready" | "inspect" | "exhausted" | "pending" | "checking" }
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
export type GraphBookmark = {
  fullscreen?: boolean;
  inspectorTop?: number;
  focus?: { row?: string; control: string };
};

type SavedView = {
  frame?: Frame;
  selected?: string;
  connectorId?: string;
  camera?: GraphCamera;
  bookmark?: GraphBookmark;
  staleError?: Error;
};
type Attachment = {
  queue: Promise<void>;
  requests: Map<string, { token: symbol; expanding: boolean }>;
  probing: Set<string>;
  retries: Map<string, { subject: string; read: BranchRead }>;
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

export function canRestoreGraph(
  client: QueryClient,
  visit: string,
  detail: RecordDetailView,
) {
  const saved = client.getQueryData<SavedView>(
    progressionVisitKey(visit, detail.artifact_generation, detail.selected, "graph"),
  );
  return Boolean(saved?.frame && !saved.staleError);
}
const idle: ReadonlyMap<string, Operation> = new Map();
const concurrentReads = 3;

function actionKey(id: string, action: GraphAction) {
  return JSON.stringify([id, action]);
}

function choiceOperationKey(id: string, choice: GraphChoice) {
  return JSON.stringify([id, choice.id, "choice"]);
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

export type InspectedChoice = { choice: GraphChoice; connector?: string };
type BranchInspection = {
  rows: InspectedChoice[];
  pending: boolean;
  error?: Error;
};

function scanBranch(
  client: QueryClient,
  overview: ProgressionOverview,
  item: GraphItem,
  direction: GraphDirection,
  inspect: boolean,
) {
  const choices = new Map<string, GraphChoice>();
  const reads: BranchRead[] = [];
  const retries: BranchRead[] = [];
  let error: Error | undefined;
  let pending = false;
  for (const family of branchFamilies(item)) {
    let offset = 0;
    for (;;) {
      const source = branchPageSource(overview, item, direction, offset, family);
      let page: GraphBranchPage;
      if (source.kind === "overview") {
        page = source.page;
      } else {
        const { read } = source;
        const query = client.getQueryState(read.queryKey);
        if (isArtifactGenerationChanged(query?.error)) {
          pending = true;
          reads.push(read);
          break;
        }
        if (!query?.data) {
          if (query?.status === "error" && query.fetchStatus !== "fetching") {
            error ??= asError(query.error);
            retries.push(read);
          } else {
            pending = true;
            if (inspect || offset === 0) reads.push(read);
          }
          break;
        }
        page = query.data.result;
      }
      for (const choice of branchChoices(item, page)) {
        const existing = choices.get(choice.id);
        if (existing?.kind === "access" && existing.optionRequirements.length) continue;
        choices.set(choice.id, choice);
      }
      try {
        const next = continuation(page, offset);
        if (next == null) break;
        offset = next;
      } catch (continuationError) {
        error ??= asError(continuationError);
        break;
      }
    }
  }
  return { choices, pending, error, reads, retries };
}

function fitsShortcut(frame: Frame, item: GraphItem, choices: GraphChoice[]) {
  if (choices.length > 4) return false;
  const graph = addGraphChoices(frame.graph, item, choices);
  if (!graph) return false;
  const next = canvasProgression(graphContents(graph));
  let added = 0;
  for (const id of next.items.keys()) {
    if (!frame.canvas.items.has(id) && ++added > 8) return false;
  }
  return true;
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
  overview: ProgressionOverview | undefined,
  incoming: Extract<GraphBranchPage, { kind: "paths" }> | undefined,
  incomingSettled: boolean,
  visit: string,
  surface: RefObject<HTMLDivElement | null>,
) {
  const client = useQueryClient();
  const generation = detail.artifact_generation;
  const root = recordId(detail.selected);
  const key = useMemo(
    () => progressionVisitKey(visit, generation, detail.selected, "graph"),
    [detail.selected, generation, visit],
  );
  const { data: saved } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: key,
    queryFn: (): SavedView => initialView,
    initialData: initialView,
    enabled: false,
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
    if (!overview || !incomingSettled) return;
    const graph = startGraph(
      overview.record.navigation,
      overview.result.prerequisites,
      detail.record.title,
      detail.record.level ?? undefined,
    );
    return incoming
      ? (expandGraphBranch(graph, graph.nodes.get(graph.anchor)!, [incoming]) ?? graph)
      : graph;
  }, [overview, incoming, incomingSettled, detail.record.title, detail.record.level]);

  useLayoutEffect(() => {
    const owner: Attachment = {
      queue: Promise.resolve(),
      requests: new Map(),
      probing: new Set(),
      retries: new Map(),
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
    if (
      !initialGraph ||
      !owner ||
      owner.stale ||
      client.getQueryData<SavedView>(key)?.frame
    )
      return;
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

  const branchState = useMemo(() => {
    const branches = new Map<string, Map<GraphDirection, BranchStatus>>();
    const reads = new Map<string, BranchRead>();
    const inspection = new Map<GraphDirection, BranchInspection>();
    const connectorOffers = new Map<string, Extract<GraphChoice, { kind: "access" }>>();
    const shortcuts = new Map<string, GraphChoice[]>();
    const retries = new Map<GraphDirection, BranchRead[]>();
    const result = {
      branches,
      reads,
      inspection,
      connectorOffers,
      shortcuts,
      retries,
      cacheVersion,
    };
    if (!frame || staleError) return result;
    const painted = choiceConnectors(frame.canvas);
    const prerequisite =
      connector && isDirectPrerequisite(connector, frame.contents)
        ? connector
        : undefined;
    const priority = new Set([selected, ...visible]);
    if (prerequisite) priority.add(prerequisite.target);
    for (const id of new Set([...priority, ...frame.canvas.items.keys()])) {
      const item = frame.canvas.items.get(id);
      if (!item || !graphSubject(item)) continue;
      if (!overview) {
        if (id === selected && !connector)
          for (const direction of graphDirections)
            inspection.set(direction, { rows: [], pending: true });
        continue;
      }
      const statuses = new Map<GraphDirection, BranchStatus>();
      branches.set(id, statuses);
      for (const direction of graphDirections) {
        const inspect = id === selected && !connector;
        const inspectOffer = id === prerequisite?.target && direction === "up";
        const scan = scanBranch(
          client,
          overview,
          item,
          direction,
          inspect || inspectOffer,
        );
        if (
          prerequisite &&
          (inspectOffer || (id === prerequisite.source && direction === "down"))
        ) {
          for (const choice of scan.choices.values()) {
            if (
              choice.kind === "access" &&
              choice.route.kind === "offer" &&
              choice.source === prerequisite.source &&
              choice.target === prerequisite.target
            ) {
              const existing = connectorOffers.get(choice.route.id);
              if (!existing?.optionRequirements.length)
                connectorOffers.set(choice.route.id, choice);
            }
          }
        }
        const operation = operations.get(actionKey(id, direction));
        const rows = [...scan.choices.values()].map((choice) => ({
          choice,
          connector: choiceConnector(painted, choice),
        }));
        const unseen = rows
          .filter(({ connector }) => !connector)
          .map(({ choice }) => choice);
        const prerequisitePeers = unseen.some(
          (choice) => choice.kind === "access" && choice.route.kind === "offer",
        )
          ? directPrerequisitePeers(
              id,
              direction,
              frame.contents,
              frame.canvas.relations.values(),
              rows,
            )
          : undefined;
        const expandable = prerequisitePeers
          ? unseen.filter(
              (choice) => !isSupersededOffer(choice, direction, prerequisitePeers),
            )
          : unseen;
        if (inspect) {
          inspection.set(direction, {
            rows,
            pending: scan.pending,
            error: scan.error,
          });
          retries.set(direction, scan.retries);
        }
        if (priority.has(id))
          for (const read of scan.reads) reads.set(JSON.stringify(read.queryKey), read);

        const key = actionKey(id, direction);
        const small =
          expandable.length &&
          !scan.pending &&
          !scan.error &&
          fitsShortcut(frame, item, expandable);
        if (small) shortcuts.set(key, expandable);
        if (operation?.status === "pending") statuses.set(direction, operation);
        else if (operation?.status === "failed")
          statuses.set(direction, { ...operation, confirmed: true });
        else if (small) statuses.set(direction, { status: "ready" });
        else if (expandable.length || scan.error || (scan.pending && rows.length))
          statuses.set(direction, { status: "inspect" });
        else
          statuses.set(direction, {
            status: scan.pending ? "checking" : "exhausted",
          });
      }
    }
    return result;
  }, [
    cacheVersion,
    client,
    connector,
    frame,
    operations,
    overview,
    selected,
    staleError,
    visible,
  ]);

  const { branches, reads, inspection, connectorOffers, shortcuts, retries } =
    branchState;

  useEffect(() => {
    const owner = attachment.current;
    if (!owner || owner.stale) return;
    const pending = new Map<string, BranchRead>();
    for (const [id, retry] of owner.retries) {
      if (retry.subject === selected && !connector) pending.set(id, retry.read);
      else owner.retries.delete(id);
    }
    for (const [id, read] of reads) pending.set(id, read);
    for (const [id, read] of pending) {
      if (owner.probing.size >= concurrentReads) break;
      if (owner.probing.has(id)) continue;
      const { options, canProbe } = branchReadDispatch(client, read);
      const retry = owner.retries.delete(id);
      if (!canProbe && !retry) continue;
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
  }, [client, connector, invalidate, reads, selected]);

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

  const rememberBookmark = useCallback(
    (bookmark: GraphBookmark) => {
      client.setQueryData<SavedView>(key, (old) =>
        old?.frame && !old.staleError
          ? { ...old, bookmark: { ...old.bookmark, ...bookmark } }
          : old,
      );
    },
    [client, key],
  );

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
      const model = before?.graph ?? initialGraph;
      if (!model) {
        setLayoutRequest(undefined);
        return;
      }
      const host = surface.current ?? document.body;
      const [next] = await Promise.all([
        arrange(
          model,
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

  function retryInspection(direction: GraphDirection) {
    const owner = attachment.current;
    if (!owner || owner.stale) return;
    for (const read of retries.get(direction) ?? [])
      owner.retries.set(JSON.stringify(read.queryKey), { subject: selected, read });
    refreshCache((version) => version + 1);
  }

  function operate(
    id: string,
    action: GraphAction,
    beforeCommit: (before: Frame, after: Frame) => void,
    choice?: GraphChoice,
  ) {
    const owner = attachment.current;
    const direction = action === "up" || action === "down" ? action : undefined;
    const operation = choice ? choiceOperationKey(id, choice) : actionKey(id, action);
    if (!owner || owner.stale || owner.requests.has(operation)) return;
    const choices = choice ? [choice] : shortcuts.get(actionKey(id, action));
    if (direction && !choices?.length) return;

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

    const commit = owner.queue.then(async () => {
      if (!valid()) return;
      const frame = client.getQueryData<SavedView>(key)?.frame;
      const target = frame?.canvas.items.get(id);
      if (!frame || !target) return;
      const painted = choiceConnectors(frame.canvas);
      const graph = choices
        ? addGraphChoices(
            frame.graph,
            target,
            choices.filter((choice) => !choiceConnector(painted, choice)),
          )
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
    void commit.then(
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
    inspection,
    connectorOffers,
    bookmark: saved.bookmark,
    rememberBookmark,
    retryInspection,
    choiceOperation: (choice: GraphChoice) =>
      operations.get(choiceOperationKey(selected, choice)),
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
