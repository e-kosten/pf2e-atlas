import type { ProgressionTarget } from "../../app/progressionLocation";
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
import type {
  ProgressionGraphPageView,
  ProgressionAccessPageView,
  ProgressionRequirementView,
} from "../../generated/atlas";
import { useDelayedLoading } from "../ui/LoadingStatus";
import { useDesktopTab } from "../../app/DesktopTabContext";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import { revealGraphCard, type GraphCamera } from "./progressionGraphCamera";
import { progressionConnectorsAreClear } from "./progressionGraphConnectors";
import { measureProgressionCards } from "./progressionGraphCards";
import {
  layoutProgression,
  type CardSize,
  type GraphLayout,
  type LayoutChange,
} from "./progressionGraphLayout";
import {
  addGraphChoices,
  branchChoices,
  choiceConnector,
  choiceConnectors,
  placedPrerequisite,
  canvasProgression,
  collapseGraphBranch,
  expandGraphBranch,
  graphContents,
  retainFocusedGrants,
  retainContributions,
  graphDirections,
  hideOtherBranches,
  graphNodeItem,
  startGraphForItem,
  graphSubject,
  startGraph,
  seedPrerequisiteChains,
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
import {
  explainConnection,
  inspectedOption,
  matchingRelationshipOffers,
  needsOfferRequirements,
  projectConnection,
  resolveChoices,
  type GraphRelationship,
  type InspectedChoice,
  type RelationshipFacts,
} from "./progressionGraphInspection";
import type { InspectorPosition } from "./progressionInspectorBookmark";
import {
  recordVisitSubject,
  progressionVisitKey,
  progressionVisitQueryOptions,
} from "./progressionVisit";
import {
  progressionQuery,
  choiceOverviewQuery,
  decisionPageQuery,
  type ChoiceOverview,
  type ProgressionRecordRoot,
  requirementConnectionsQuery,
  requirementOverviewQuery,
  type ProgressionGraphRootRead,
  type RequirementOverview,
} from "./recordExploreQueries";

export type GraphScope = { key: string; choices: readonly GraphChoice[] };
export type GraphAction =
  GraphDirection | "collapse-up" | "collapse-down" | "hide" | "unpin";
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
  fullscreenTop?: number;
  returnConnector?: string;
  detailJump?: { fullscreen: boolean; top: number };
  entry?: InspectorPosition;
  details?: InspectorPosition;
};

export type GraphVisitSnapshot = {
  disclosures?: ReadonlyMap<string, boolean>;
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
type CachedBranch =
  BranchResponse | RequirementOverview | ChoiceOverview | ProgressionAccessPageView;
type BranchRead = {
  queryKey: QueryKey;
  fetch: (client: QueryClient, refresh: boolean) => Promise<CachedBranch>;
};

export type ProgressionGraphRoot =
  | {
      kind: "record";
      detail: ProgressionRecordRoot;
      recordRoot?: ProgressionGraphRootRead;
      incoming?: Extract<GraphBranchPage, { kind: "graph" }>["page"];
      incomingSettled: boolean;
    }
  | {
      kind: "choice";
      generation: string;
      overview: ChoiceOverview;
      subject?: ProgressionTarget;
    }
  | {
      kind: "requirement";
      generation: string;
      overview: RequirementOverview;
      subject?: ProgressionTarget;
    };

function graphVisitSubject(root: ProgressionGraphRoot) {
  return root.kind === "record"
    ? recordVisitSubject(root.detail)
    : (root.subject ?? root.overview.node.subject);
}

function readBranch<T extends CachedBranch, Key extends QueryKey>(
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
const initialView: GraphVisitSnapshot = {};

export function canRestoreGraph(
  client: QueryClient,
  visit: string,
  detail: ProgressionRecordRoot,
) {
  const saved = client.getQueryData<GraphVisitSnapshot>(
    progressionVisitKey(
      visit,
      detail.artifact_generation,
      recordVisitSubject(detail),
      "graph",
    ),
  );
  return Boolean(saved?.frame && !saved.staleError);
}
const idle: ReadonlyMap<string, Operation> = new Map();
const concurrentReads = 3;

function actionKey(id: string, action: GraphAction, scope?: GraphScope) {
  return JSON.stringify([id, action, scope?.key]);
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

function rootSubjectScope(root: ProgressionGraphRoot, key: string) {
  return root.kind === "record" && root.detail.selected.record_key === key
    ? root.detail.visitScope
    : undefined;
}
function knownPrerequisites(root: ProgressionGraphRoot, owner: string) {
  if (root.kind !== "record" || !root.recordRoot) return;
  const { recordRoot } = root;
  return owner === recordRoot.record.navigation.record_key
    ? recordRoot.result.prerequisites
    : recordRoot.prerequisite_branches?.find((child) => child.record_key === owner)
        ?.prerequisites;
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
  if (subject.kind === "choice") {
    if (
      root.kind === "choice" &&
      subjectId(root.subject ?? root.overview.node.subject) === subjectId(subject)
    ) {
      return { kind: "decision", overview: root.overview } as const;
    }
    return {
      kind: "query",
      read: readBranch(
        choiceOverviewQuery(subject.key, generation, subject.visit_scope),
      ),
    } as const;
  }
  if (subject.kind === "requirement") {
    if (
      root.kind === "requirement" &&
      offset === 0 &&
      root.overview.node.subject.kind === "requirement" &&
      root.overview.node.subject.key === subject.key &&
      root.overview.node.visit_scope === subject.visit_scope
    ) {
      return { kind: "decision", overview: root.overview } as const;
    }
    if (offset === 0)
      return {
        kind: "query",
        read: readBranch(
          requirementOverviewQuery(subject.key, generation, {
            scope: subject.visit_scope,
          }),
        ),
      } as const;
    return {
      kind: "query",
      read: readBranch(
        requirementConnectionsQuery(
          subject.key,
          generation,
          pathDirection,
          offset,
          subject.visit_scope,
        ),
      ),
    } as const;
  }
  const recordKey = subject.record_key;
  if (family === "requirements" && direction === "up" && offset === 0) {
    const prerequisites =
      subject.visit_scope === rootSubjectScope(root, recordKey)
        ? knownPrerequisites(root, recordKey)
        : undefined;
    if (prerequisites) {
      const page: GraphBranchPage = { kind: "prerequisites", prerequisites };
      return { kind: "overview", page } as const;
    }
  }
  const read = progressionQuery(
    recordKey,
    generation,
    family === "graph"
      ? { kind: "graph", direction: pathDirection, offset }
      : direction === "up"
        ? { kind: "prerequisites" }
        : { kind: "required_by", offset },
    false,
    subject.visit_scope,
  );
  return { kind: "query", read: readBranch(read) } as const;
}

export type BranchInspection = {
  rows: InspectedChoice[];
  focused?: ReadonlySet<string>;
  outcomePages?: ProgressionGraphPageView[];
  choiceOverview?: ChoiceOverview;
  qualifications?: string[];
  pending: boolean;
  error?: Error;
};

// The first pages for one direction can arrive in any order. Keep controls
// for painted connections available, then reveal new groups together with
// their actions. Release once per selection, even for a slow read or retry.
export function useOpeningInspection(selected: string, branch?: BranchInspection) {
  const selection = useMemo(() => ({ selected }), [selected]);
  const [released, setReleased] = useState<typeof selection>();
  const opening = !!branch?.pending && !branch.error && released !== selection;
  const expired = useDelayedLoading(opening, selection);
  if (branch && released !== selection && (!opening || expired)) setReleased(selection);
  if (!opening || expired) return branch;
  return {
    ...branch,
    rows: branch.rows.filter(
      ({ connector, via, choice }) =>
        connector || via || branch.focused?.has(choice.id),
    ),
    outcomePages: undefined,
  };
}

function decisionBranch(
  overview: ChoiceOverview,
  direction: GraphDirection,
): GraphBranchPage {
  const { node, active, options } = overview;
  const decisions =
    direction === "down"
      ? {
          direct_options: options ?? undefined,
          facts: node.facts,
          qualifications: node.qualifications,
        }
      : {
          choices: active
            ? [
                {
                  ...active.choice,
                  role: "provider" as const,
                  subject: active.provider.subject,
                  visit_scope: active.provider.visit_scope,
                  title: active.provider.label,
                  option_count: active.provider.option_count,
                  qualifications: [
                    ...(active.via ? ["Through " + active.via.label] : []),
                    ...(active.choice.qualifications ?? []),
                  ],
                },
              ]
            : [],
        };
  return {
    kind: "graph",
    subject: node.subject,
    direction: direction === "down" ? "outgoing" : "incoming",
    offset: 0,
    page: { links: [], dependents: [], decisions },
  };
}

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
  const outcomePages: ProgressionGraphPageView[] = [];
  const reads: BranchRead[] = [];
  const retries: BranchRead[] = [];
  let error: Error | undefined;
  let pending = false;
  const subject = graphSubject(item)!;
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  let choiceOverview: ChoiceOverview | undefined;
  let options: ProgressionAccessPageView | undefined;
  let qualifications: string[] | undefined;
  function cached(read: BranchRead, offset: number) {
    const query = client.getQueryState<CachedBranch, Error>(read.queryKey);
    if (isArtifactGenerationChanged(query?.error)) {
      pending = true;
      reads.push(read);
      return;
    }
    if (query?.data) return query.data;
    if (query?.status === "error" && query.fetchStatus !== "fetching") {
      error ??= query.error ?? undefined;
      retries.push(read);
    } else {
      pending = true;
      if (inspect || offset === 0) reads.push(read);
    }
  }
  function collect(page: GraphBranchPage) {
    for (const choice of branchChoices(item, page, (owner) =>
      rootSubjectScope(root, owner) ? undefined : knownPrerequisites(root, owner),
    )) {
      const existing = choices.get(choice.id);
      if (existing?.kind === "access" && existing.optionRequirements !== undefined)
        continue;
      choices.set(choice.id, choice);
    }
  }
  for (const family of families) {
    let offset = 0;
    for (;;) {
      const source = branchPageSource(root, item, direction, offset, family);
      let page: GraphBranchPage;
      if (source.kind === "overview") page = source.page;
      else {
        const value =
          source.kind === "decision" ? source.overview : cached(source.read, offset);
        if (!value) break;
        if ("result" in value) page = value.result;
        else if ("kind" in value && value.kind === "overview") {
          const pathDirection = direction === "up" ? "incoming" : "outgoing";
          page = {
            kind: "graph",
            subject,
            direction: pathDirection,
            offset,
            page: {
              ...value[pathDirection],
              ...(direction === "down"
                ? {
                    decisions: {
                      facts: value.node.facts,
                      qualifications: value.node.qualifications,
                    },
                  }
                : {}),
            },
          };
        } else if ("kind" in value) {
          choiceOverview = value;
          page = decisionBranch(value, direction);
        } else throw new Error("Invalid progression branch.");
      }
      if (page.kind === "prerequisites") prerequisites = page.prerequisites;
      if (page.kind === "graph") {
        options ??= page.page.decisions?.direct_options;
        qualifications ??= page.page.decisions?.qualifications;
        if (
          inspect &&
          (page.page.grants ||
            page.page.source_notes ||
            page.page.contributions ||
            page.page.casting)
        )
          outcomePages.push(page.page);
      }
      collect(page);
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
  // A first decision page travels with the parent. Its cursor belongs to
  // that collection, independently of the enclosing connection stream.
  if (options && subject.kind !== "requirement") {
    let offset = options.next_offset;
    while (offset != null) {
      const value = cached(
        readBranch(decisionPageQuery(subject, generation, options, offset)),
        offset,
      );
      if (!value || !("entries" in value)) break;
      collect({
        kind: "graph",
        subject,
        direction: "outgoing",
        offset,
        page: { links: [], dependents: [], decisions: { direct_options: value } },
      });
      if (value.next_offset != null && value.next_offset <= offset) {
        error = new Error("Invalid option page continuation.");
        break;
      }
      offset = value.next_offset;
    }
  }
  return {
    choices,
    outcomePages,
    choiceOverview,
    qualifications,
    pending,
    error,
    reads,
    retries,
    prerequisites,
  };
}

function storeRelationship(
  saved: GraphVisitSnapshot,
  relationship?: GraphRelationship,
): GraphVisitSnapshot {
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

function selectEntry(
  saved: GraphVisitSnapshot,
  id: string,
  rootId: string,
): GraphVisitSnapshot {
  const next = storeRelationship(saved);
  if ((saved.selected ?? rootId) === id) return next;
  // The old inspector's focus and scroll position belong to its own entry.
  return {
    ...next,
    selected: id,
    bookmark: {
      ...next.bookmark,
      entry: { inspectorTop: 0 },
      returnConnector: undefined,
    },
  };
}

function readRelationship(
  client: QueryClient,
  root: ProgressionGraphRoot,
  projection: ReturnType<typeof projectConnection>,
  inspection: Map<GraphDirection, BranchInspection>,
) {
  const result: RelationshipFacts & {
    reads: BranchRead[];
    retries: BranchRead[];
    pending: boolean;
    error?: Error;
  } = { offers: [], reads: [], retries: [], pending: false };
  const target = projection?.target;
  if (!projection || !target || graphSubject(target)?.kind !== "record") return result;

  function addRead(scan: ReturnType<typeof scanBranch>) {
    result.reads.push(...scan.reads);
    result.retries.push(...scan.retries);
    result.pending ||= scan.pending;
    result.error ??= scan.error;
  }

  if (projection.direct) {
    const choices = graphDirections.flatMap(
      (direction) => inspection.get(direction)?.rows.map(({ choice }) => choice) ?? [],
    );
    if (root.kind !== "record" || root.recordRoot) {
      const scan = scanBranch(client, root, target, "up", true, ["graph"]);
      addRead(scan);
      choices.push(...scan.choices.values());
    } else result.pending = true;
    result.offers = matchingRelationshipOffers(projection.direct, choices);
  }

  if (needsOfferRequirements(projection, result.offers)) {
    if (root.kind !== "record" || root.recordRoot) {
      const scan = scanBranch(client, root, target, "up", true, ["requirements"]);
      addRead(scan);
      result.requirements = scan.prerequisites;
    } else result.pending = true;
  }
  return result;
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

function prune(frame: Frame, id: string, action: GraphAction, scope?: GraphScope) {
  const { graph, contents, canvas } = frame;
  if (action === "unpin" && scope && canvas.indirect?.has(scope.key)) {
    const drawnWitnesses = new Set(graph.drawnWitnesses);
    if (drawnWitnesses.delete(scope.key)) return { ...graph, drawnWitnesses };
  }
  const direction = foldDirection(action);
  if (direction)
    return collapseGraphBranch(graph, id, direction, contents, canvas, scope?.choices);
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

function startupIncomingPage(
  detail: ProgressionRecordRoot,
  incoming: Extract<GraphBranchPage, { kind: "graph" }>["page"] | undefined,
): GraphBranchPage | undefined {
  if (!incoming?.record_routes?.length) return;
  return {
    kind: "graph",
    subject: { kind: "record", record_key: detail.selected.record_key },
    direction: "incoming",
    offset: 0,
    page: { record_routes: incoming.record_routes, links: [], dependents: [] },
  };
}

function initialProgressionGraph(root: ProgressionGraphRoot) {
  if (root.kind === "record") {
    if (!root.recordRoot || !root.incomingSettled) return;
    const base = startGraph(
      root.recordRoot.record.navigation,
      root.recordRoot.result.prerequisites,
      root.detail.record.title,
      root.detail.record.level ?? undefined,
      root.recordRoot.record.identity,
      {
        target: {
          kind: "record",
          record_key: root.detail.selected.record_key,
          visit_scope: root.detail.visitScope,
        },
        optionCount: root.recordRoot.result.workspace_header.option_count,
        qualifications: root.recordRoot.result.workspace_header.qualifications,
        visitLabel: root.detail.visitScope
          ? root.recordRoot.result.workspace_header.qualifications?.[0]
          : undefined,
      },
    );
    const graph = seedPrerequisiteChains(
      base,
      root.recordRoot.result.prerequisites,
      root.recordRoot.prerequisite_branches,
    );
    const incoming = startupIncomingPage(root.detail, root.incoming);
    return incoming
      ? (expandGraphBranch(graph, graph.nodes.get(graph.anchor)!, [incoming]) ?? graph)
      : graph;
  }
  const item = graphNodeItem(root.overview.node);
  if (root.kind === "choice" && root.overview.active)
    item.visitLabel = "Through " + root.overview.active.provider.label;
  const graph = startGraphForItem(item);
  if (root.kind === "choice") return graph;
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
  const selection = graphVisitSubject(root);
  return (client: QueryClient, visit: string) => {
    client.setQueryData<GraphVisitSnapshot>(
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
  staged = false,
  initialPage?: ProgressionGraphPageView,
) {
  const active = useDesktopTab()?.active !== false && !staged;
  const client = useQueryClient();
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  const identity = useMemo(() => graphVisitSubject(root), [root]);
  const key = useMemo(
    () => progressionVisitKey(visit, generation, identity, "graph"),
    [identity, generation, visit],
  );
  const rootId =
    root.kind === "record"
      ? subjectId({
          kind: "record",
          record_key: root.detail.selected.record_key,
          visit_scope: root.detail.visitScope,
        })
      : subjectId({
          ...root.overview.node.subject,
          visit_scope: root.overview.node.visit_scope,
        });
  const initialGraph = useMemo(() => initialProgressionGraph(root), [root]);
  const { data: saved } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: key,
    queryFn: (): GraphVisitSnapshot => initialView,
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
      stale: !!client.getQueryData<GraphVisitSnapshot>(key)?.staleError,
    };
    attachment.current = owner;
    return () => {
      attachment.current = undefined;
      owner.requests.clear();
      setOperations(idle);
      if (currentCamera.current) {
        client.setQueryData<GraphVisitSnapshot>(key, (old) => ({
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
      client.setQueryData<GraphVisitSnapshot>(key, (old) => ({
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
      client.getQueryData<GraphVisitSnapshot>(key)?.frame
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
        if (frame)
          client.setQueryData<GraphVisitSnapshot>(key, (old) => ({ ...old, frame }));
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
      if (item?.decision && id === selected) {
        const choices = new Map<string, GraphChoice>();
        retainContributions(frame.canvas, id, "down", choices);
        inspection.set("down", {
          rows: [...choices.values()].map((choice) => ({
            choice,
            connector: choiceConnector(painted, choice),
          })),
          pending: false,
        });
      }
      if (!item || !graphSubject(item)) continue;
      if (root.kind === "record" && !root.recordRoot) {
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
        const focused = new Set<string>();
        if (
          initialPage &&
          id === rootId &&
          inspect &&
          direction === "down" &&
          (scan.pending || scan.error)
        ) {
          for (const choice of branchChoices(item, {
            kind: "graph",
            direction: "outgoing",
            subject: graphSubject(item)!,
            page: initialPage,
            offset: 0,
          })) {
            focused.add(choice.id);
            if (!scan.choices.has(choice.id)) scan.choices.set(choice.id, choice);
          }
        }
        if (
          inspect ||
          [...scan.choices.values()].some(
            (choice) => choice.kind === "access" && choice.contribution,
          )
        )
          retainContributions(frame.canvas, id, direction, scan.choices);
        if (inspect && direction === "down")
          retainFocusedGrants(frame.canvas, id, scan.choices);
        const operation = operations.get(actionKey(id, direction));
        const rows = resolveChoices(
          id,
          direction,
          [...scan.choices.values()]
            .map((candidate) => placedPrerequisite(frame.graph, candidate))
            .map((choice) => ({
              choice,
              connector: choiceConnector(painted, choice),
              via: frame.canvas.indirect?.get(choice.id),
            })),
        );
        const expandable = rows
          .filter(
            ({ connector, represented, via, choice }) =>
              !connector &&
              !represented &&
              !via &&
              !(choice.kind === "access" && choice.inlineDecision),
          )
          .map(({ choice }) => choice);
        if (inspect) {
          inspection.set(direction, {
            rows,
            focused,
            outcomePages: scan.outcomePages,
            choiceOverview: scan.choiceOverview,
            qualifications: scan.qualifications,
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
    frame,
    operations,
    root,
    selected,
    staleError,
    visible,
    initialPage,
    rootId,
  ]);

  const { branches, reads, inspection, shortcuts, retries } = branchState;
  const selectedInspection =
    selection?.kind === "choice" ? inspection.get(selection.direction) : undefined;
  const currentRow = useMemo(
    () =>
      selection?.kind === "choice" && selectedInspection
        ? inspectedOption(selectedInspection.rows, selection.direction, selection.id)
        : undefined,
    [selectedInspection, selection],
  );
  const relationship = useMemo(() => {
    if (selection?.kind === "connector") return connector ? selection : undefined;
    if (!selection || selection.subject !== selected) return;
    if (currentRow) return { ...selection, row: currentRow };
    if (!selectedInspection || selectedInspection.pending || selectedInspection.error)
      return selection;
  }, [connector, currentRow, selected, selectedInspection, selection]);

  useLayoutEffect(() => {
    if (!selection || relationship || !frame) return;
    client.setQueryData<GraphVisitSnapshot>(key, (old) =>
      old && sameRelationship(old.relationship, selection)
        ? storeRelationship(old)
        : old,
    );
  }, [client, frame, key, relationship, selection]);

  const projection = useMemo(
    () =>
      frame && relationship
        ? projectConnection(frame.contents, relationship, connector)
        : undefined,
    [connector, frame, relationship],
  );
  const relationshipState = useMemo(
    () => readRelationship(client, root, projection, inspection),
    [client, inspection, projection, root],
  );
  const explanation = useMemo(() => {
    if (!projection) return;
    const { offers, requirements, pending, error } = relationshipState;
    const previous = saved.relationshipFacts;
    const facts =
      (pending || error) && previous
        ? {
            offers: projection.direct
              ? matchingRelationshipOffers(projection.direct, [
                  ...previous.offers,
                  ...offers,
                ])
              : offers,
            requirements: requirements ?? previous.requirements,
          }
        : { offers, requirements };
    return explainConnection(projection, facts);
  }, [projection, relationshipState, saved.relationshipFacts]);

  useLayoutEffect(() => {
    const { offers, requirements, pending, error } = relationshipState;
    if (!relationship || pending || error || (!offers.length && !requirements)) return;
    client.setQueryData<GraphVisitSnapshot>(key, (old) =>
      old && sameRelationship(old.relationship, relationship) && !old.staleError
        ? { ...old, relationshipFacts: { offers, requirements } }
        : old,
    );
  }, [client, key, relationship, relationshipState]);

  useEffect(() => {
    const owner = attachment.current;
    if (!active || !owner || owner.stale) return;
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
  }, [
    active,
    client,
    invalidate,
    reads,
    relationship,
    relationshipState.reads,
    selected,
  ]);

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
    client.setQueryData<GraphVisitSnapshot>(key, (old) => {
      if (!old || old.staleError || !old.frame?.canvas.items.has(id)) return old;
      return selectEntry(old, id, rootId);
    });
  }

  function prepareFollow(
    id: string,
    viewport: CardSize,
    entry: InspectorPosition,
    fullscreenTop?: number,
  ) {
    const current = client.getQueryData<GraphVisitSnapshot>(key);
    const frame = current?.frame;
    const node = frame?.layout.nodes.find((candidate) => candidate.id === id);
    if (!current || !frame || !node || current.staleError) return;
    const camera = currentCamera.current;
    rememberBookmark({ entry, fullscreenTop });
    return {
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
    } satisfies GraphVisitSnapshot;
  }

  function selectConnector(id?: string) {
    client.setQueryData<GraphVisitSnapshot>(key, (old) => {
      if (
        !old ||
        old.staleError ||
        (id && !old.frame?.layout.edges.some((edge) => edge.id === id))
      )
        return old;
      return storeRelationship(old, id ? { kind: "connector", id } : undefined);
    });
  }

  function selectRelationship(direction: GraphDirection, id: string) {
    const row = inspectedOption(inspection.get(direction)?.rows ?? [], direction, id);
    if (!row) return;
    client.setQueryData<GraphVisitSnapshot>(key, (old) => {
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
        id,
        // Keep the resolved row readable while a restored visit refetches its pages.
        row,
      });
    });
  }

  function updateCamera(camera: GraphCamera, settled: boolean) {
    currentCamera.current = camera;
    if (settled)
      client.setQueryData<GraphVisitSnapshot>(key, (old) => ({ ...old, camera }));
  }

  const rememberBookmark = useCallback(
    (bookmark: GraphBookmark) => {
      client.setQueryData<GraphVisitSnapshot>(key, (old) =>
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
    const committed = client.getQueryData<GraphVisitSnapshot>(key)?.frame;
    if (orientation && committed?.orientation === orientation) {
      setLayoutRequest(undefined);
      return;
    }

    setLayoutRequest({ orientation, status: "pending" });
    const commit = owner.queue.then(async () => {
      if (!valid()) return;
      const before = client.getQueryData<GraphVisitSnapshot>(key)?.frame;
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
      client.setQueryData<GraphVisitSnapshot>(key, (old) => ({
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
    if (relationship.kind === "choice" && !currentRow && selectedInspection?.error) {
      for (const read of retries.get(relationship.direction) ?? [])
        owner.retries.set(JSON.stringify(read.queryKey), {
          subject: selected,
          relationship,
          read,
        });
    }
    refreshCache((version) => version + 1);
  }

  async function recoverInitialIncoming(
    retry: () => Promise<
      Extract<GraphBranchPage, { kind: "graph" }>["page"] | undefined
    >,
    beforeCommit: (before: Frame, after: Frame) => void,
  ) {
    const owner = attachment.current;
    if (!owner || owner.stale || root.kind !== "record") return;
    const page = startupIncomingPage(root.detail, await retry());
    if (page && owner === attachment.current && !owner.stale)
      operate(rootId, "up", beforeCommit, undefined, page);
  }

  function operate(
    id: string,
    action: GraphAction,
    beforeCommit: (before: Frame, after: Frame) => void,
    choice?: GraphChoice,
    incoming?: GraphBranchPage,
    scope?: GraphScope,
  ) {
    const owner = attachment.current;
    const direction = action === "up" || action === "down" ? action : undefined;
    const operation = choice
      ? choiceOperationKey(id, choice)
      : actionKey(id, action, scope);
    if (!owner || owner.stale || owner.requests.has(operation)) return;
    const choices = !direction
      ? undefined
      : (scope?.choices ?? (choice ? [choice] : shortcuts.get(actionKey(id, action))));
    if (direction && !choices?.length && !incoming) return;

    const token = Symbol();
    const canceled: string[] = [];
    // A scoped cut runs against the latest queued frame. An earlier expansion
    // may also include choices outside the cut, even on the same connector.
    if (!direction && !scope) {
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
    const current = () =>
      valid() &&
      (!scope ||
        (client.getQueryData<GraphVisitSnapshot>(key)?.selected ?? rootId) === id);

    const commit = owner.queue.then(async () => {
      if (!current()) return;
      const frame = client.getQueryData<GraphVisitSnapshot>(key)?.frame;
      const target = frame?.canvas.items.get(id);
      if (!frame || !target) return;
      const painted = choiceConnectors(frame.canvas);
      const graph = incoming
        ? expandGraphBranch(frame.graph, target, [incoming])
        : choices
          ? addGraphChoices(
              frame.graph,
              target,
              choices
                .map((choice) => placedPrerequisite(frame.graph, choice))
                .filter((choice) => !choiceConnector(painted, choice)),
            )
          : prune(frame, id, action, scope);
      if (!graph) return;
      const next = await arrange(
        graph,
        surface.current ?? document.body,
        frame.orientation,
        frame,
        id,
        direction ?? (action === "hide" ? "hide" : "collapse"),
      );
      if (!current()) return;
      if (!next) throw new GraphClearanceError();
      beforeCommit(frame, next);
      client.setQueryData<GraphVisitSnapshot>(key, (old) => {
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
            next.layout.edges.some(
              (edge) =>
                edge.id === relationship.id &&
                edge.access === frame.canvas.relations.get(edge.id)?.access,
            ));
        return {
          ...(staysSelected ? old : selectEntry(old, nextSelected, rootId)),
          frame: next,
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
    recoverInitialIncoming,
    selected,
    select,
    prepareFollow,
    connector,
    selectConnector,
    selectRelationship,
    relationship,
    explanation,
    relationshipPending:
      relationshipState.pending ||
      Boolean(
        relationship?.kind === "choice" && !currentRow && selectedInspection?.pending,
      ),
    relationshipError:
      relationshipState.error ??
      (relationship?.kind === "choice" && !currentRow
        ? selectedInspection?.error
        : undefined),
    retryRelationship,
    branches,
    inspection,
    bookmark: saved.bookmark,
    rememberBookmark,
    retryInspection,
    choiceOperation: (choice: GraphChoice) =>
      operations.get(choiceOperationKey(selected, choice)),
    pruning,
    operation: (action: GraphAction, scope?: GraphScope) =>
      operations.get(actionKey(selected, action, scope)),
    canCollapse: (action: GraphAction, scope: GraphScope) =>
      !!frame && !!prune(frame, selected, action, scope),
    disclosures: saved.disclosures,
    setDisclosure: (group: string, open: boolean) =>
      client.setQueryData<GraphVisitSnapshot>(
        key,
        (old) =>
          old && { ...old, disclosures: new Map(old.disclosures).set(group, open) },
      ),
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
