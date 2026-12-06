import {
  useQuery,
  useQueryClient,
  type QueryClient,
  type QueryKey,
  type FetchQueryOptions,
} from "@tanstack/react-query";
import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from "react";
import type { ProgressionRequirementView } from "../../generated/atlas";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import { revealGraphCard, type GraphCamera } from "./progressionGraphCamera";
import { progressionConnectorsAreClear } from "./progressionGraphConnectors";
import { measureProgressionCards } from "./progressionGraphCards";
import {
  layoutProgression,
  type CardSize,
  type GraphLayout,
  type LayoutChange,
  type ProgressionEdge,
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
  graphItemId,
  hideOtherBranches,
  recordId,
  directPrerequisitePeers,
  graphNodeItem,
  startGraphForItem,
  graphSubject,
  isDirectPrerequisite,
  isSupersededOffer,
  startGraph,
  subjectId,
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
import { progressionVisitKey, progressionVisitQueryOptions } from "./progressionVisit";
import {
  progressionQuery,
  type ProgressionRecordRoot,
  requirementConnectionsQuery,
  type ProgressionOverview,
  type RequirementOverview,
} from "./recordExploreQueries";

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
export type GraphInspectorBookmark = {
  inspectorTop?: number;
  row?: { id: string; offset: number };
  focus?: { row?: string; control: string };
};
export type GraphBookmark = GraphInspectorBookmark & {
  fullscreen?: boolean;
  fullscreenTop?: number;
  returnConnector?: string;
  detailJump?: { fullscreen: boolean; top: number };
  entry?: GraphInspectorBookmark;
  details?: GraphInspectorBookmark;
};

export type GraphRelationship =
  | { kind: "connector"; id: string }
  | {
      kind: "choice";
      subject: string;
      direction: GraphDirection;
      id: string;
      choice: GraphChoice;
    };

type AccessChoice = Extract<GraphChoice, { kind: "access" }>;
type RelationshipFacts = {
  offers: AccessChoice[];
  requirements?: readonly ProgressionRequirementView[];
};

type SavedView = {
  frame?: Frame;
  selected?: string;
  relationship?: GraphRelationship;
  relationshipFacts?: RelationshipFacts;
  camera?: GraphCamera;
  bookmark?: GraphBookmark;
  staleError?: Error;
};
type Attachment = {
  queue: Promise<void>;
  requests: Map<string, { token: symbol; expanding: boolean }>;
  probing: Set<string>;
  retries: Map<
    string,
    { subject: string; relationship?: GraphRelationship; read: BranchRead }
  >;
  layoutToken?: symbol;
  stale: boolean;
};
export class GraphClearanceError extends Error {}
type LayoutRequest = {
  orientation?: GraphOrientation;
  status: "pending" | "failed";
};
type BranchResponse = { result: GraphBranchPage };
type BranchRead = {
  queryKey: QueryKey;
  fetch: (client: QueryClient, refresh: boolean) => Promise<BranchResponse>;
};

export type ProgressionGraphRoot =
  | {
      kind: "record";
      detail: ProgressionRecordRoot;
      overview?: ProgressionOverview;
      incoming?: Extract<GraphBranchPage, { kind: "graph" }>["page"];
      incomingSettled: boolean;
    }
  | { kind: "requirement"; generation: string; overview: RequirementOverview };

function readBranch<T extends BranchResponse, Key extends QueryKey>(
  options: FetchQueryOptions<T, Error, T, Key>,
): BranchRead {
  return {
    queryKey: options.queryKey,
    fetch: (client, refresh) =>
      client.fetchQuery(refresh ? { ...options, staleTime: 0 } : options),
  };
}

const recordBranchFamilies = ["requirements", "graph"] as const;
const subjectBranchFamilies = ["graph"] as const;
type BranchFamily = (typeof recordBranchFamilies)[number];

function branchFamilies(item: GraphItem) {
  return item.kind === "record" ? recordBranchFamilies : subjectBranchFamilies;
}
const initialView: SavedView = {};

export function canRestoreGraph(
  client: QueryClient,
  visit: string,
  detail: ProgressionRecordRoot,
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

function sameRelationship(first?: GraphRelationship, second?: GraphRelationship) {
  if (first === second) return true;
  if (!first || !second || first.id !== second.id || first.kind !== second.kind)
    return false;
  return (
    first.kind === "connector" ||
    (second.kind === "choice" &&
      first.subject === second.subject &&
      first.direction === second.direction)
  );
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
  root: ProgressionGraphRoot,
  item: GraphItem,
  direction: GraphDirection,
  offset: number,
  family: BranchFamily,
) {
  const subject = graphSubject(item)!;
  const pathDirection = direction === "up" ? "incoming" : "outgoing";
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  if (subject.kind === "requirement") {
    if (
      root.kind === "requirement" &&
      offset === 0 &&
      root.overview.node.subject.kind === "requirement" &&
      root.overview.node.subject.key === subject.key
    ) {
      const page: GraphBranchPage = {
        kind: "graph",
        subject,
        direction: pathDirection,
        offset,
        page: root.overview[pathDirection],
      };
      return { kind: "overview", page } as const;
    }
    return {
      kind: "query",
      read: readBranch(
        requirementConnectionsQuery(subject.key, generation, pathDirection, offset),
      ),
    } as const;
  }
  const recordKey = subject.record_key;
  if (
    root.kind === "record" &&
    family === "requirements" &&
    offset === 0 &&
    recordKey === root.overview?.record.navigation.record_key
  ) {
    const page: GraphBranchPage =
      direction === "up"
        ? { kind: "prerequisites", prerequisites: root.overview.result.prerequisites }
        : { kind: "required_by", page: root.overview.result.required_by };
    return { kind: "overview", page } as const;
  }
  if (
    root.kind === "record" &&
    family === "graph" &&
    offset === 0 &&
    recordKey === root.overview?.record.navigation.record_key
  ) {
    const page = root.overview.result[pathDirection];
    if (page)
      return {
        kind: "overview",
        page: { kind: "graph", subject, direction: pathDirection, offset, page },
      } as const;
  }
  const read = progressionQuery(
    recordKey,
    generation,
    family === "graph"
      ? { kind: "graph", direction: pathDirection, offset }
      : direction === "up"
        ? { kind: "prerequisites" }
        : { kind: "required_by", offset },
  );
  return { kind: "query", read: readBranch(read) } as const;
}

export type InspectedChoice = { choice: GraphChoice; connector?: string };
type BranchInspection = {
  rows: InspectedChoice[];
  pending: boolean;
  error?: Error;
};

function scanBranch(
  client: QueryClient,
  root: ProgressionGraphRoot,
  item: GraphItem,
  direction: GraphDirection,
  inspect: boolean,
  families: readonly BranchFamily[] = branchFamilies(item),
) {
  let prerequisites: readonly ProgressionRequirementView[] | undefined;
  const choices = new Map<string, GraphChoice>();
  const reads: BranchRead[] = [];
  const retries: BranchRead[] = [];
  let error: Error | undefined;
  let pending = false;
  for (const family of families) {
    let offset = 0;
    for (;;) {
      const source = branchPageSource(root, item, direction, offset, family);
      let page: GraphBranchPage;
      if (source.kind === "overview") {
        page = source.page;
      } else {
        const { read } = source;
        const query = client.getQueryState<BranchResponse, Error>(read.queryKey);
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
      if (page.kind === "prerequisites") prerequisites = page.prerequisites;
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
  return { choices, pending, error, reads, retries, prerequisites };
}

function storeRelationship(
  saved: SavedView,
  relationship?: GraphRelationship,
): SavedView {
  if (sameRelationship(saved.relationship, relationship)) return saved;
  return {
    ...saved,
    relationship,
    relationshipFacts: undefined,
    bookmark: saved.bookmark && {
      ...saved.bookmark,
      details: undefined,
      detailJump: undefined,
    },
  };
}

function readRelationship(
  client: QueryClient,
  root: ProgressionGraphRoot,
  frame: Frame | undefined,
  relationship: GraphRelationship | undefined,
  connector: ProgressionEdge | undefined,
  inspection: Map<GraphDirection, BranchInspection>,
) {
  const result = {
    offers: new Map<string, AccessChoice>(),
    requirements: undefined as readonly ProgressionRequirementView[] | undefined,
    reads: [] as BranchRead[],
    retries: [] as BranchRead[],
    pending: false,
    error: undefined as Error | undefined,
  };
  if (!frame || !relationship) return result;

  const choice = relationship.kind === "choice" ? relationship.choice : undefined;
  const access = choice?.kind === "access" ? choice : undefined;
  const direct =
    connector && isDirectPrerequisite(connector, frame.contents)
      ? connector
      : choice && relationship.kind === "choice" && choice.kind !== "access"
        ? directChoiceEndpoints(
            frame,
            relationship.subject,
            relationship.direction,
            choice,
          )
        : undefined;
  const targetId = connector?.target ?? access?.target ?? direct?.target;
  const target = targetId
    ? (frame.contents.items.get(targetId) ??
      (choice && graphItemId(choice.item) === targetId ? choice.item : undefined))
    : undefined;
  const targetSubject = target && graphSubject(target);

  function addRead(scan: ReturnType<typeof scanBranch>) {
    result.reads.push(...scan.reads);
    result.retries.push(...scan.retries);
    result.pending ||= scan.pending;
    result.error ??= scan.error;
  }

  if (direct && target && targetSubject?.kind === "record") {
    const matchingOffers = (choices: Iterable<GraphChoice>) => {
      for (const choice of choices) {
        if (
          choice.kind !== "access" ||
          choice.route.kind !== "offer" ||
          choice.source !== direct.source ||
          choice.target !== direct.target
        )
          continue;
        if (!result.offers.get(choice.route.id)?.optionRequirements.length)
          result.offers.set(choice.route.id, choice);
      }
    };
    for (const direction of graphDirections)
      matchingOffers(inspection.get(direction)?.rows.map(({ choice }) => choice) ?? []);
    if (root.kind === "requirement" || root.overview) {
      const scan = scanBranch(client, root, target, "up", true, ["graph"]);
      addRead(scan);
      matchingOffers(scan.choices.values());
    } else result.pending = true;
  }

  result.requirements = [
    access?.optionRequirements,
    connector?.optionRequirements,
    ...[...result.offers.values()].map(({ optionRequirements }) => optionRequirements),
  ].find((requirements) => requirements?.length);
  const offer =
    access?.route.kind === "offer" ||
    connector?.access?.some(({ kind }) => kind === "offer") ||
    result.offers.size > 0;
  if (!result.requirements && offer && target && targetSubject?.kind === "record") {
    if (root.kind === "requirement" || root.overview) {
      const scan = scanBranch(client, root, target, "up", true, ["requirements"]);
      addRead(scan);
      result.requirements = scan.prerequisites;
    } else result.pending = true;
  }
  return result;
}

function directChoiceEndpoints(
  frame: Frame,
  subject: string,
  direction: GraphDirection,
  choice: GraphChoice,
) {
  const [peer] = directPrerequisitePeers(
    subject,
    direction,
    frame.contents,
    [],
    [{ choice }],
  );
  if (peer)
    return direction === "up"
      ? { source: peer, target: subject }
      : { source: subject, target: peer };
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

function initialProgressionGraph(root: ProgressionGraphRoot) {
  if (root.kind === "record") {
    if (!root.overview || !root.incomingSettled) return;
    const graph = startGraph(
      root.overview.record.navigation,
      root.overview.result.prerequisites,
      root.detail.record.title,
      root.detail.record.level ?? undefined,
    );
    const incoming = root.incoming;
    if (!incoming?.record_routes?.length) return graph;
    const providers: GraphBranchPage = {
      kind: "graph",
      subject: {
        kind: "record",
        record_key: root.overview.record.navigation.record_key,
      },
      direction: "incoming",
      offset: 0,
      page: { record_routes: incoming.record_routes, links: [], dependents: [] },
    };
    return (
      expandGraphBranch(graph, graph.nodes.get(graph.anchor)!, [providers]) ?? graph
    );
  }
  const item = graphNodeItem(root.overview.node);
  const graph = startGraphForItem(item);
  const initial: GraphBranchPage = {
    kind: "graph",
    subject: root.overview.node.subject,
    direction: "incoming",
    offset: 0,
    page: root.overview.incoming,
  };
  // Keep broad requirements readable in the inspector until a route is chosen.
  return [...branchChoices(item, initial)].length <= 4
    ? (expandGraphBranch(graph, item, [initial]) ?? graph)
    : graph;
}

export async function prepareProgressionGraph(
  root: ProgressionGraphRoot,
  host: HTMLElement,
) {
  const graph = initialProgressionGraph(root);
  if (!graph) throw new Error("Progression graph data is incomplete.");
  const frame = await arrange(graph, host, readGraphOrientation());
  if (!frame) throw new GraphClearanceError();
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  const selection =
    root.kind === "record" ? root.detail.selected : root.overview.node.subject;
  return (client: QueryClient, visit: string) => {
    client.setQueryData<SavedView>(
      progressionVisitKey(visit, generation, selection, "graph"),
      { frame },
    );
  };
}

/** The committed view survives the visit; requests and queued commits belong to the attachment. */
export function useProgressionGraph(
  root: ProgressionGraphRoot,
  visit: string,
  surface: RefObject<HTMLDivElement | null>,
) {
  const client = useQueryClient();
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  const identity =
    root.kind === "record" ? root.detail.selected : root.overview.node.subject;
  const key = useMemo(
    () => progressionVisitKey(visit, generation, identity, "graph"),
    [identity, generation, visit],
  );
  const rootId =
    root.kind === "record"
      ? recordId(root.detail.selected)
      : subjectId(root.overview.node.subject);
  const initialGraph = useMemo(() => initialProgressionGraph(root), [root]);
  const { data: saved } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: key,
    queryFn: (): SavedView => initialView,
    initialData: initialView,
    enabled: false,
  });
  const { frame, staleError } = saved;
  const selected = saved.selected ?? rootId;
  const selection = saved.relationship;
  const connector =
    selection?.kind === "connector"
      ? frame?.layout.edges.find(({ id }) => id === selection.id)
      : undefined;
  const currentCamera = useRef(saved.camera);
  const attachment = useRef<Attachment | undefined>(undefined);
  const [cacheVersion, refreshCache] = useState(0);
  const [visible, setVisible] = useState<string[]>([]);
  const [operations, setOperations] = useState(idle);
  const [initialError, setInitialError] = useState<Error>();
  const [preferredOrientation] = useState(readGraphOrientation);
  const [layoutRequest, setLayoutRequest] = useState<LayoutRequest>();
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
    const shortcuts = new Map<string, GraphChoice[]>();
    const retries = new Map<GraphDirection, BranchRead[]>();
    const result = {
      branches,
      reads,
      inspection,
      shortcuts,
      retries,
      cacheVersion,
    };
    if (!frame || staleError) return result;
    const painted = choiceConnectors(frame.canvas);
    const priority = new Set([selected, ...visible]);
    for (const id of new Set([...priority, ...frame.canvas.items.keys()])) {
      const item = frame.canvas.items.get(id);
      if (!item || !graphSubject(item)) continue;
      if (root.kind === "record" && !root.overview) {
        if (id === selected)
          for (const direction of graphDirections)
            inspection.set(direction, { rows: [], pending: true });
        continue;
      }
      const statuses = new Map<GraphDirection, BranchStatus>();
      branches.set(id, statuses);
      for (const direction of graphDirections) {
        const inspect = id === selected;
        const scan = scanBranch(client, root, item, direction, inspect);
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
  }, [cacheVersion, client, frame, operations, root, selected, staleError, visible]);

  const { branches, reads, inspection, shortcuts, retries } = branchState;
  const selectedInspection =
    selection?.kind === "choice" ? inspection.get(selection.direction) : undefined;
  const currentChoice =
    selection?.kind === "choice"
      ? selectedInspection?.rows.find(({ choice }) => choice.id === selection.id)
          ?.choice
      : undefined;
  const relationship = useMemo(() => {
    if (selection?.kind === "connector") return connector ? selection : undefined;
    if (!selection || selection.subject !== selected) return;
    if (currentChoice) return { ...selection, choice: currentChoice };
    if (!selectedInspection || selectedInspection.pending || selectedInspection.error)
      return selection;
  }, [connector, currentChoice, selected, selectedInspection, selection]);

  useLayoutEffect(() => {
    if (!selection || relationship || !frame) return;
    client.setQueryData<SavedView>(key, (old) =>
      old && sameRelationship(old.relationship, selection)
        ? storeRelationship(old)
        : old,
    );
  }, [client, frame, key, relationship, selection]);

  const relationshipState = useMemo(
    () => readRelationship(client, root, frame, relationship, connector, inspection),
    [client, connector, frame, inspection, relationship, root],
  );
  const relationshipFacts = useMemo(() => {
    const { offers, requirements, pending, error } = relationshipState;
    const previous = saved.relationshipFacts;
    if (!(pending || error) || !previous) return { offers, requirements };
    return {
      offers: new Map([
        ...previous.offers.map((offer) => [offer.route.id, offer] as const),
        ...offers,
      ]),
      requirements: requirements ?? previous.requirements,
    };
  }, [relationshipState, saved.relationshipFacts]);

  useLayoutEffect(() => {
    const { offers, requirements, pending, error } = relationshipState;
    if (!relationship || pending || error || (!offers.size && !requirements)) return;
    client.setQueryData<SavedView>(key, (old) =>
      old && sameRelationship(old.relationship, relationship) && !old.staleError
        ? { ...old, relationshipFacts: { offers: [...offers.values()], requirements } }
        : old,
    );
  }, [client, key, relationship, relationshipState]);

  useEffect(() => {
    const owner = attachment.current;
    if (!owner || owner.stale) return;
    const pending = new Map<string, BranchRead>();
    for (const [id, retry] of owner.retries) {
      if (
        retry.subject === selected &&
        (!retry.relationship || sameRelationship(retry.relationship, relationship))
      )
        pending.set(id, retry.read);
      else owner.retries.delete(id);
    }
    for (const read of relationshipState.reads)
      pending.set(JSON.stringify(read.queryKey), read);
    for (const [id, read] of reads) pending.set(id, read);
    for (const [id, read] of pending) {
      if (owner.probing.size >= concurrentReads) break;
      if (owner.probing.has(id)) continue;
      const query = client.getQueryState(read.queryKey);
      const mismatch = isArtifactGenerationChanged(query?.error);
      const retry = owner.retries.delete(id);
      if (query?.status === "error" && !mismatch && !retry) continue;
      owner.probing.add(id);
      void read
        .fetch(client, mismatch || retry)
        .catch((error: unknown) => invalidate(owner, error))
        .finally(() => {
          owner.probing.delete(id);
          if (attachment.current === owner && !owner.stale)
            refreshCache((value) => value + 1);
        });
    }
  }, [client, invalidate, reads, relationship, relationshipState.reads, selected]);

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
    client.setQueryData<SavedView>(key, (old) => {
      if (!old || old.staleError || !old.frame?.canvas.items.has(id)) return old;
      return { ...storeRelationship(old), selected: id };
    });
  }

  function prepareFollow(
    id: string,
    viewport: CardSize,
    entry: GraphInspectorBookmark,
    fullscreenTop?: number,
  ) {
    const current = client.getQueryData<SavedView>(key);
    const frame = current?.frame;
    const node = frame?.layout.nodes.find((candidate) => candidate.id === id);
    if (!current || !frame || !node || current.staleError) return;
    const camera = currentCamera.current;
    rememberBookmark({ entry, fullscreenTop });
    const next: SavedView = {
      frame,
      selected: id,
      camera: camera && {
        ...camera,
        viewport: revealGraphCard(node, viewport, camera.viewport),
      },
      bookmark: {
        fullscreen: current.bookmark?.fullscreen,
        fullscreenTop,
        entry: { inspectorTop: 0, focus: { control: node.data.label } },
      },
    };
    return (nextVisit: string) => {
      client.setQueryData<SavedView>(
        progressionVisitKey(nextVisit, generation, identity, "graph"),
        next,
      );
    };
  }

  function selectConnector(id?: string) {
    client.setQueryData<SavedView>(key, (old) => {
      if (
        !old ||
        old.staleError ||
        (id && !old.frame?.layout.edges.some((edge) => edge.id === id))
      )
        return old;
      return storeRelationship(old, id ? { kind: "connector", id } : undefined);
    });
  }

  function selectRelationship({
    direction,
    row,
  }: {
    direction: GraphDirection;
    row: InspectedChoice;
  }) {
    client.setQueryData<SavedView>(key, (old) => {
      if (
        !old ||
        old.staleError ||
        (old.selected ?? rootId) !== selected ||
        !old.frame?.canvas.items.has(selected)
      )
        return old;
      return storeRelationship(old, {
        kind: "choice",
        subject: selected,
        direction,
        id: row.choice.id,
        choice: row.choice,
      });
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
          ? {
              ...old,
              bookmark: {
                ...old.bookmark,
                ...bookmark,
                entry: bookmark.entry
                  ? { ...old.bookmark?.entry, ...bookmark.entry }
                  : old.bookmark?.entry,
                details:
                  bookmark.details && old.relationship
                    ? { ...old.bookmark?.details, ...bookmark.details }
                    : old.bookmark?.details,
              },
            }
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

  function retryRelationship() {
    const owner = attachment.current;
    if (!owner || owner.stale || !relationship) return;
    for (const read of relationshipState.retries)
      owner.retries.set(JSON.stringify(read.queryKey), {
        subject: selected,
        relationship,
        read,
      });
    if (relationship.kind === "choice" && !currentChoice && selectedInspection?.error) {
      for (const read of retries.get(relationship.direction) ?? [])
        owner.retries.set(JSON.stringify(read.queryKey), {
          subject: selected,
          relationship,
          read,
        });
    }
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
        if (!old) return old;
        const selected = old.selected ?? rootId;
        const nextSelected = next.canvas.items.has(selected)
          ? selected
          : next.canvas.items.has(id)
            ? id
            : graph.anchor;
        const relationship = old.relationship;
        const staysSelected =
          nextSelected === selected &&
          (relationship?.kind !== "connector" ||
            next.layout.edges.some((edge) => edge.id === relationship.id));
        return {
          ...(staysSelected ? old : storeRelationship(old)),
          frame: next,
          selected: nextSelected,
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
    rootId,
    selected,
    select,
    prepareFollow,
    connector,
    selectConnector,
    selectRelationship,
    relationship,
    relationshipRequirements: relationshipFacts.requirements,
    relationshipPending:
      relationshipState.pending ||
      Boolean(
        relationship?.kind === "choice" &&
        !currentChoice &&
        selectedInspection?.pending,
      ),
    relationshipError:
      relationshipState.error ??
      (relationship?.kind === "choice" && !currentChoice
        ? selectedInspection?.error
        : undefined),
    retryRelationship,
    branches,
    inspection,
    connectorOffers: relationshipFacts.offers,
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
