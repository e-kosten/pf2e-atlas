import { quickSections } from "./progressionQuickChoices";
import { DirectionDemand, loadDirections } from "./progressionDirections";
export type { GraphBookmark, GraphVisitSnapshot } from "./progressionGraphTransition";
import type { ProgressionTarget } from "../../app/progressionLocation";
import {
  useQueries,
  useQuery,
  useQueryClient,
  type QueryClient,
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
  ProgressionPathContextView,
  ProgressionLinkView,
} from "../../generated/atlas";
import {
  graphReadTarget,
  arrivalTarget,
  graphInspectionTarget,
  followVisit,
  activeArrival,
  unresolvedVisits,
} from "./progressionGraphVisit";
import { progressionContextQuery, sameTarget } from "./progressionContextQueries";
import { useDelayedLoading } from "../ui/LoadingStatus";
import { useDesktopTab } from "../../app/DesktopTabContext";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import { revealGraphCard, type GraphCamera } from "./progressionGraphCamera";
import {
  proposedAddition,
  proposedBatch,
  removalEffects,
  removableCard,
  type GraphAddition,
} from "./progressionGraphProposal";
import { arrangeDrawing } from "./progressionGraphArrangement";
import {
  displayGraph,
  locateRowPorts,
  displayedCard,
  displayedConnector,
} from "./progressionGraphDisplay";
import { measureProgressionCards } from "./progressionGraphCards";
import {
  describeRelation,
  type CardSize,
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
  cutGraph,
  restoreGraphInput,
  expandGraphBranch,
  graphContents,
  retainFocusedGrants,
  retainContributions,
  graphDirections,
  hideOtherBranches,
  graphNodeId,
  graphItemId,
  poolCard,
  selectionCard,
  type Arrival,
  graphNodeItem,
  startGraphForItem,
  graphSubject,
  graphAnchor,
  linkedTarget,
  linkItem,
  type GraphPath,
  startGraph,
  seedPrerequisiteChains,
  subjectId,
  type GraphBranchPage,
  isComparison,
  type GraphChoice,
  type GraphDirection,
  type GraphItem,
  type GraphModel,
  type GraphRelation,
} from "./progressionGraphModel";
import {
  orientGraphLayout,
  readGraphOrientation,
  rememberGraphOrientation,
  sizeForGraphLayout,
  type GraphOrientation,
} from "./progressionGraphOrientation";
import {
  completedInspectorSection,
  explainConnection,
  inspectedOption,
  inspectorGroups,
  type InspectorSection,
  matchingRelationshipOffers,
  needsOfferRequirements,
  projectConnection,
  projectQuickConnection,
  quickConnection,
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
  choiceMembersQuery,
  type ChoiceOverview,
  type ProgressionRecordRoot,
} from "./recordExploreQueries";
import {
  applyGraphOperation,
  rememberPool,
  sameRelationship,
  selectEntry,
  storeRelationship,
  type GraphFrame as Frame,
  type GraphBookmark,
  type GraphVisitSnapshot,
} from "./progressionGraphTransition";
import {
  rootTarget,
  asError,
  type BranchRead,
  type ProgressionGraphRoot,
  scanBranch,
  scanVisits,
} from "./progressionBranchScan";

export type GraphScope = {
  key: string;
  choices: readonly GraphChoice[];
  owner?: ProgressionTarget;
  version?: symbol;
  exact?: boolean;
  groupSize?: number;
  nodes?: readonly string[];
  uses?: readonly string[];
  additions?: readonly GraphAddition[];
};
export type QuickSource = {
  owner: ProgressionTarget;
  sections: Map<GraphDirection, InspectorSection[]>;
  complete: Set<string>;
  pending: boolean;
  error?: Error;
  retry: BranchRead[];
  ambiguous: boolean;
};
export type GraphAction =
  | GraphDirection
  | "collapse-up"
  | "collapse-down"
  | "hide"
  | "unpin"
  | "remove"
  | "restore";
export type Operation = { status: "pending" } | { status: "failed"; error: Error };

export type BranchStatus =
  | { status: "ready" | "inspect" | "exhausted" | "pending" | "checking" }
  | { status: "failed"; error: Error; confirmed: boolean };

type Attachment = {
  queue: Promise<void>;
  requests: Map<string, { token: symbol; expanding: boolean }>;
  probing: Set<string>;
  passive?: Promise<void>;
  failedDirections: Set<string>;
  repaired: Set<string>;
  retries: Map<
    string,
    {
      subject: string;
      relationship?: GraphRelationship;
      previewToken?: symbol;
      read: BranchRead;
    }
  >;
  layoutToken?: symbol;
  stale: boolean;
};
export class GraphClearanceError extends Error {
  constructor(
    readonly retry?: () => void,
    readonly expanding = false,
  ) {
    super("Could not find a clear layout");
  }
}
type LayoutRequest = {
  orientation?: GraphOrientation;
  status: "pending" | "failed";
};

/** A comparison shares only the immutable frame and camera. Its inspector
 * state belongs to the old evaluated target, including pending disclosures. */
// A card identifies its offer. Remember an inspected subset separately so
// selecting a sibling does not reset the level or alter the drawn evidence.
export function transferGraph(
  saved: GraphVisitSnapshot | undefined,
  target: ProgressionTarget,
  anchor: ProgressionLinkView | undefined,
  generation: string,
): GraphVisitSnapshot | undefined {
  if (!saved?.frame || saved.staleError || saved.generation !== generation) return;
  const prior = graphInspectionTarget(saved);
  const exact = subjectId(target);
  const items = saved.frame.canvas.items;
  // A member can be displayed on a shared card. Both an exact visit and
  // the service's anchor for an edited visit must resolve that same card.
  function locate(visit: ProgressionTarget) {
    const id = subjectId(visit);
    if (items.has(id)) return id;
    for (const [key, card] of items) {
      const subject = graphSubject(card);
      if (
        (subject && sameTarget(subject, visit)) ||
        card.arrivals?.some((a) => sameTarget(a.target, visit))
      )
        return key;
    }
  }
  const base = anchor && linkedTarget(anchor);
  // A scheduled choice has one card per occurrence. Its group and
  // filters describe the current visit and can change its member domain.
  const scheduled =
    anchor?.step?.scheduled &&
    prior?.kind === "choice" &&
    target.kind === "choice" &&
    prior.key === target.key
      ? (saved.selected ?? saved.frame.graph.anchor)
      : undefined;
  const selected =
    locate(target) ??
    scheduled ??
    (base && locate(base)) ??
    (anchor && graphItemId(linkItem(anchor)));
  if (!selected) return;
  // Widening a real offer previews the general collection. Keep both
  // the drawing and its camera intact. Only Draw may add the new source.
  let preview: GraphItem | undefined;
  if (!saved.frame.canvas.items.has(selected)) {
    if (
      !anchor ||
      anchor.visit_scope ||
      target.kind !== "pool" ||
      prior?.kind !== "pool" ||
      prior.key !== target.key ||
      subjectId(anchor.subject) !== subjectId({ kind: "pool", key: target.key })
    )
      return;
    preview = linkItem(anchor);
  }
  if (
    prior &&
    subjectId(prior) === exact &&
    (saved.selected ?? saved.frame.graph.anchor) === selected
  )
    return saved;
  return {
    frame: saved.frame,
    camera: saved.camera,
    selected,
    generation,
    poolVisits: rememberPool(saved, selected),
    active: {
      anchor: selected,
      target,
      preview,
      // An edited schedule is attached to its occurrence. A lightweight
      // schedule has no supplier arrival that could support an offer binding.
      offer: anchor?.step?.scheduled
        ? undefined
        : (anchor?.step?.offer ??
          items
            .get(selected)
            ?.arrivals?.find(
              (a) =>
                sameTarget(a.target, target) || (base && sameTarget(a.target, base)),
            )?.step.offer),
    },
    bookmark: { fullscreen: saved.bookmark?.fullscreen, entry: { inspectorTop: 0 } },
  };
}

function graphVisitSubject(root: ProgressionGraphRoot) {
  return root.kind === "record" ? recordVisitSubject(root.detail) : rootTarget(root);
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
  return Boolean(
    saved?.frame &&
    saved.generation === detail.artifact_generation &&
    !saved.staleError,
  );
}

const idle: ReadonlyMap<string, Operation> = new Map();

const concurrentReads = 3;

function withoutLayoutFailures(operations: ReadonlyMap<string, Operation>) {
  const next = new Map(operations);
  for (const [key, operation] of operations)
    if (operation.status === "failed" && operation.error instanceof GraphClearanceError)
      next.delete(key);
  return next;
}

function actionKey(id: string, action: GraphAction, scope?: GraphScope) {
  return JSON.stringify([id, action, scope?.key, scope?.choices.map((c) => c.id)]);
}

function choiceOperationKey(id: string, choice: GraphChoice) {
  return JSON.stringify([id, choice.id, "choice"]);
}

export type BranchInspection = {
  prerequisites?: ReturnType<typeof scanBranch>["prerequisites"];
  rows: InspectedChoice[];
  focused?: ReadonlySet<string>;
  outcomePages?: ProgressionGraphPageView[];
  choiceOverview?: ChoiceOverview;
  related?: ProgressionLinkView[];
  qualifications?: string[];
  optionInstructions?: string[];
  pending: boolean;
  error?: Error;
};

// The first pages for one direction can arrive in any order. Keep controls
// for painted connections available, then reveal new groups together with
// their actions. Release once per selection, even for a slow read or retry.
export function useOpeningInspection(
  selected: string,
  branch?: BranchInspection,
  showAnswers = false,
) {
  const selection = useMemo(() => ({ selected }), [selected]);
  const [released, setReleased] = useState<typeof selection>();
  // The first answer page was prepared for this exact path. Waiting for
  // unrelated connections here would briefly empty a working inspector.
  const opening =
    !!branch?.pending &&
    !branch.error &&
    released !== selection &&
    !(
      showAnswers &&
      branch.rows.some(
        ({ choice }) => choice.kind === "access" && !isComparison(choice),
      )
    );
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

type DrawnVisits = {
  client: QueryClient;
  item: GraphItem;
  outgoing: readonly GraphRelation[];
  fresh: readonly Arrival[];
  current: () => boolean;
};

async function verifyDrawnMembers(
  graph: GraphModel,
  { client, item, outgoing, fresh, current }: DrawnVisits,
  generation: string,
) {
  for (const arrival of fresh) {
    const owner = arrival.target;
    if (owner.kind === "record") continue;
    const missing = new Map<string, string>();
    for (const edge of outgoing) {
      // The same card also hosts edits to a selector. An edited answer
      // belongs to that specific domain, never to the broad anchor.
      const member = edge.access?.find(({ path }) => {
        if (!path?.answer) return false;
        const proof = path.evidence;
        if (!proof) return path.owner.kind === "pool";
        if (proof.kind === "member") return proof.step.pool === arrival.step.pool;
        return !!proof.predecessor;
      });
      if (!member) continue;
      if (
        edge.access?.some(
          (r) =>
            (r.path?.evidence?.predecessor ?? r.path?.evidence?.step.offer) ===
            arrival.step.offer,
        )
      )
        continue;
      // Suppression is per checked offer. A surviving supplier may still
      // require verification for the same answer on a different visit.
      const answer = member.path!.answer!;
      const removed =
        graph.excluded &&
        [...graph.excluded.values()].some(
          ({ source, target, path }) =>
            source === edge.source &&
            target === edge.target &&
            path.answer === answer &&
            sameTarget(path.owner, owner) &&
            (path.evidence?.predecessor ?? path.evidence?.step.offer) ===
              arrival.step.offer,
        );
      if (!removed) missing.set(answer, edge.target);
    }
    const ids = [...missing.keys()].sort();
    for (let i = 0; i < ids.length; i += 72) {
      if (!current()) return graph;
      const slice = ids.slice(i, i + 72);
      const page = await client.fetchQuery(
        choiceMembersQuery(owner, generation, slice, arrival.step),
      );
      const choices = branchChoices(
        item,
        {
          kind: "graph",
          subject: owner,
          direction: "outgoing",
          offset: 0,
          page: {
            links: [],
            dependents: [],
            decisions: { direct_options: page },
          },
        },
        undefined,
        { owner, arrival, providerLabel: arrival.label },
      );
      const verified = [...choices].filter(
        (c) =>
          c.kind === "access" &&
          c.route.path?.answer &&
          missing.get(c.route.path.answer) === c.target,
      );
      const answers = new Set(
        verified.flatMap((c) =>
          c.kind === "access" && c.route.path?.answer ? [c.route.path.answer] : [],
        ),
      );
      if (answers.size !== slice.length)
        throw new Error("Could not verify every drawn option. Retry this connection.");
      graph =
        addGraphChoices(
          graph,
          item,
          verified.filter((c) => !graph.excluded?.has(c.id)),
        ) ?? graph;
    }
  }

  return graph;
}

async function verifyDrawnConsequences(
  graph: GraphModel,
  { client, item, outgoing, fresh, current }: DrawnVisits,
  root: ProgressionGraphRoot,
) {
  const drawn = new Set(
    outgoing
      .filter((e) =>
        e.access?.some(
          (r) =>
            r.path?.evidence?.kind === "consequence" || r.path?.evidence?.predecessor,
        ),
      )
      .map((e) => e.target),
  );
  if (!drawn.size) return graph;
  for (const arrival of fresh) {
    if (!current()) return graph;
    const readVisit = () =>
      scanBranch(
        client,
        root,
        item,
        "down",
        false,
        ["graph"],
        arrival.target,
        undefined,
        arrival,
        "drawn_consequences",
      );
    let scan = readVisit();
    const requested = new Set<string>();
    while (scan.reads.length || scan.retries.length) {
      for (const read of [...scan.reads, ...scan.retries]) {
        if (!current()) return graph;
        const key = JSON.stringify(read.queryKey);
        if (requested.has(key))
          throw scan.error ?? new Error("Could not verify this connection.");
        requested.add(key);
        await read.fetch(client, scan.retries.includes(read));
      }
      scan = readVisit();
    }
    if (scan.error) throw scan.error;
    const supported = [...scan.choices.values()].filter(
      (c) =>
        c.kind === "access" &&
        (c.route.path?.evidence?.kind === "consequence" ||
          c.route.path?.evidence?.predecessor) &&
        drawn.has(c.target),
    );
    graph =
      addGraphChoices(
        graph,
        item,
        supported.filter((c) => !graph.excluded?.has(c.id)),
      ) ?? graph;
  }

  return graph;
}

// Validate only the paths that meet at an already drawn edge. Looking at a
// directory or drawing a separate comparison is never a membership assertion.
async function reconcilePaths(
  client: QueryClient,
  root: ProgressionGraphRoot,
  graph: GraphModel,
  generation: string,
  current: () => boolean,
) {
  // Adding a second supplier can prove another way to reach a drawn
  // member, which can in turn supply the next choice. Work only on the
  // displayed edges and process each new visit at most once, even in cycles.
  const checked = new Set<string>();
  while (current()) {
    const before = graph;
    const contents = graphContents(graph);
    const bySource = new Map<string, GraphRelation[]>();
    for (const relation of contents.relations.values()) {
      const edges = bySource.get(relation.source) ?? [];
      edges.push(relation);
      bySource.set(relation.source, edges);
    }
    for (const [id, item] of contents.items) {
      const outgoing = bySource.get(id);
      if (!outgoing || !item.arrivals?.length) continue;
      const record = item.target?.kind === "record";
      // Even the first supplier can meet a drawn, unbound member trace.
      // Verify it against this offer without discarding the original trail.
      if (record ? item.arrivals.length < 2 : !item.step) continue;
      const fresh = item.arrivals.filter((a) => {
        const key = JSON.stringify([id, a.step.offer, subjectId(a.target)]);
        if (checked.has(key)) return false;
        checked.add(key);
        return true;
      });
      if (!fresh.length) continue;
      const visits = { client, item, outgoing, fresh, current };
      graph = record
        ? await verifyDrawnConsequences(graph, visits, root)
        : await verifyDrawnMembers(graph, visits, generation);
    }
    if (graph === before) break;
  }
  return graph;
}

function readRelationship(
  client: QueryClient,
  root: ProgressionGraphRoot,
  projection: ReturnType<typeof projectConnection>,
  localChoices: () => GraphChoice[],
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
    const choices = localChoices();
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

function foldDirection(action: GraphAction) {
  if (action === "collapse-up") return "up";
  if (action === "collapse-down") return "down";
}

function prune(frame: Frame, id: string, action: GraphAction, scope?: GraphScope) {
  const { graph, contents, canvas } = frame;
  if (action === "remove")
    return cutGraph(
      graph,
      scope?.nodes || scope?.uses || scope?.exact
        ? { nodes: scope.nodes, uses: scope.uses, choices: scope.choices }
        : { node: id },
    );
  if (action === "restore" && scope) return restoreGraphInput(graph, scope.key);
  if (scope?.exact && foldDirection(action))
    return cutGraph(graph, { choices: scope.choices });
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
  wider = false,
  valid?: () => boolean,
): Promise<Frame | undefined> {
  const contents = graphContents(graph);
  const canvas = canvasProgression(contents);
  const origin = current?.origin ?? graph.anchor;
  const drawing = displayGraph(graph, contents, canvas, origin);
  const sizes = sizeForGraphLayout(
    await measureProgressionCards(drawing, surface, orientation),
    orientation,
  );
  const previous =
    current?.orientation === orientation ? current.logicalLayout : undefined;
  const requested = id ?? graph.anchor;
  const anchor = drawing.items.has(requested)
    ? requested
    : ([...drawing.items].find(
        ([, entry]) =>
          entry.kind === "group" &&
          entry.members.some((m) => m.relation.target === requested),
      )?.[0] ?? graph.anchor);
  const viewportElement = surface.querySelector<HTMLElement>(
    ".progression-graph__viewport",
  );
  const w = viewportElement?.clientWidth,
    h = viewportElement?.clientHeight;
  const viewport =
    w && h
      ? orientation === "top-down"
        ? { width: w, height: h }
        : { width: h, height: w }
      : undefined;
  const logicalLayout = await arrangeDrawing(
    locateRowPorts(drawing, sizes, orientation === "left-to-right"),
    sizes,
    {
      anchor,
      previous,
      change,
      viewport,
      orientation,
      wider,
      current: valid,
    },
  );
  if (!logicalLayout) return;
  return {
    version: Symbol(),
    origin,
    layoutRevision: current?.layoutRevision,
    orientation,
    graph,
    contents,
    canvas,
    logicalLayout,
    layout: orientGraphLayout(logicalLayout, orientation),
  };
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

function initialProgressionGraph(
  root: ProgressionGraphRoot,
  context?: ProgressionPathContextView,
) {
  if (root.kind === "record") {
    if (!root.recordRoot || !root.incomingSettled) return;
    const selection = root.recordRoot.result.workspace_header.selection;
    const step = selection?.choice.step;
    const base = startGraph(
      root.recordRoot.record.navigation,
      root.recordRoot.result.prerequisites,
      root.detail.record.title,
      root.detail.record.level ?? undefined,
      root.recordRoot.record.identity,
      graphAnchor(
        {
          kind: "record",
          label: root.detail.record.title,
          ...(step && selection
            ? {
                displayKey: selectionCard(
                  root.detail.selected.record_key,
                  step,
                  selection.choice.role,
                ),
                sourceLabel: selection.provider.label,
                initial: {
                  step,
                  target: rootTarget(root),
                  title: root.detail.record.title,
                  qualifications:
                    root.recordRoot.result.workspace_header.qualifications,
                  label: selection.provider.label,
                  count: root.recordRoot.result.workspace_header.option_count,
                },
              }
            : {}),
          navigation: root.recordRoot.record.navigation,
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
        context?.anchor,
      ),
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
  const item = graphAnchor(graphNodeItem(root.overview.node), context?.anchor);
  if (root.kind === "choice" && root.overview.active) {
    const { provider, choice } = root.overview.active;
    if (choice.step) {
      item.step = context?.anchor?.step ?? choice.step;
      item.displayKey = poolCard(item.step, choice.subject);
      item.sourceLabel = provider.label;
      item.initial = {
        step: item.step,
        title: item.label,
        qualifications: item.qualifications,
        maximum: item.offerMaximum,
        label: provider.label,
        target: graphSubject(item)!,
        count: context?.anchor?.option_count ?? choice.option_count,
      };
    }
    item.visitLabel = "Through " + root.overview.active.provider.label;
    item.visitSource = graphNodeId(root.overview.active.provider);
  }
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
  prior: (() => GraphVisitSnapshot | undefined) | undefined,
  client: QueryClient,
) {
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  const target = rootTarget(root);
  const context = await client.fetchQuery(progressionContextQuery(target, generation));
  // Both directions determine the position of the editor. Prepare their
  // first pages together so a path edit cannot briefly remove the incoming
  // section and jump the inspector. Later pages still load progressively.
  if (prior && target.kind === "record")
    await Promise.all(
      (["incoming", "outgoing"] as const).map((direction) =>
        client.fetchQuery(
          progressionQuery(
            target.record_key,
            generation,
            { kind: "graph", direction, offset: 0 },
            false,
            target.visit_scope,
          ),
        ),
      ),
    );
  const retained = transferGraph(prior?.(), target, context.anchor, generation);
  const graph = retained?.frame?.graph ?? initialProgressionGraph(root, context);
  if (!graph) throw new Error("Progression graph data is incomplete.");
  const frame = retained?.frame ?? (await arrange(graph, host, readGraphOrientation()));
  if (!frame) throw new GraphClearanceError();
  const selection = graphVisitSubject(root);
  return (client: QueryClient, visit: string) => {
    client.setQueryData<GraphVisitSnapshot>(
      progressionVisitKey(visit, generation, selection, "graph"),
      retained ?? {
        frame,
        generation,
        active: {
          anchor: frame.graph.anchor,
          target,
          offer: frame.graph.nodes.get(frame.graph.anchor)?.initial?.step.offer,
        },
      },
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
  activeBody?: RefObject<HTMLDivElement | null>,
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
  const target = useMemo(() => rootTarget(root), [root]);
  const { data: saved } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: key,
    queryFn: (): GraphVisitSnapshot => initialView,
    initialData: initialView,
    enabled: false,
  });
  const { frame, staleError, selected: selectedId, active: binding } = saved;
  // Saving connector evidence or a bookmark must not start another branch
  // scan. A prerequisite card may derive its subject from its navigation.
  const visits = useMemo(
    () => ({
      poolVisits: saved.poolVisits,
      frame,
      staleError,
      selected: selectedId,
      active: binding,
    }),
    [frame, staleError, selectedId, binding, saved.poolVisits],
  );
  const activeTarget = useMemo(
    () => graphReadTarget(visits) ?? target,
    [visits, target],
  );
  const context = useQuery(progressionContextQuery(activeTarget, generation));
  const initialGraph = useMemo(
    () =>
      frame || !context.data ? undefined : initialProgressionGraph(root, context.data),
    [frame, root, context.data],
  );
  const rootId = frame?.graph.anchor ?? initialGraph?.anchor ?? subjectId(target);
  const selected = saved.selected ?? rootId;
  const preview =
    binding?.anchor === selected && !frame?.canvas.items.has(selected)
      ? binding.preview
      : undefined;
  const evaluatedId = subjectId(activeTarget);
  const selection = saved.relationship;
  const connector = useMemo(() => {
    if (selection?.kind !== "connector" || !frame) return;
    const edge = frame.canvas.relations.get(selection.id);
    if (edge) return describeRelation(frame.canvas, edge);
  }, [frame, selection]);
  const currentCamera = useRef(saved.camera);
  const priorSelection = useRef({ id: selected, target: evaluatedId });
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
      failedDirections: new Set(),
      repaired: new Set(),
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

  useLayoutEffect(() => {
    if (
      priorSelection.current.id === selected &&
      priorSelection.current.target !== evaluatedId
    ) {
      attachment.current?.requests.clear();
      attachment.current?.retries.clear();
      setOperations(idle);
    }
    priorSelection.current = { id: selected, target: evaluatedId };
  }, [selected, evaluatedId]);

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
          client.setQueryData<GraphVisitSnapshot>(key, (old) => ({
            ...old,
            frame,
            generation,
            active: {
              anchor: frame.graph.anchor,
              target,
              offer: frame.graph.nodes.get(frame.graph.anchor)?.initial?.step.offer,
            },
          }));
        else setInitialError(new GraphClearanceError());
      },
      (error: unknown) => {
        if (live && !owner.stale && !owner.layoutToken) setInitialError(asError(error));
      },
    );
    return () => {
      live = false;
    };
  }, [client, initialGraph, key, preferredOrientation, surface, generation, target]);

  const [demand, setDemand] = useState<{
    ids: string[];
    preview?: { key: string; token: symbol };
  }>();
  const owners = useMemo(
    () =>
      (demand?.ids ?? []).flatMap((id) => {
        const item =
          frame?.canvas.items.get(id) ?? (id === selected ? preview : undefined);
        if (!item || !graphSubject(item)) return [];
        const visit = id === selected ? visits.active : followVisit(visits, id);
        const owner =
          id === selected ? activeTarget : (visit?.target ?? graphSubject(item)!);
        return [
          {
            id,
            owner,
            ambiguous: !!unresolvedVisits({ ...visits, selected: id, active: visit }),
          },
        ];
      }),
    [demand, frame, selected, visits, activeTarget, preview],
  );
  // A large drawing should never dispatch an unbounded burst of
  // path-context requests. Cached results and failed reads free their slot.
  let available = concurrentReads;
  const contexts = useQueries({
    queries: owners.map(({ owner }) => {
      const query = progressionContextQuery(owner, generation);
      const state = client.getQueryState(query.queryKey);
      const start = !state?.data && state?.status !== "error" && available-- > 0;
      return { ...query, enabled: active && (!!state?.data || start) };
    }),
    combine: (queries) =>
      queries.map(({ data, isPending, error, refetch }) => ({
        data,
        isPending,
        error,
        refetch,
      })),
  });
  const branchState = useMemo(() => {
    const branches = new Map<string, Map<GraphDirection, BranchStatus>>();
    const reads = new Map<string, BranchRead>();
    const passive = new DirectionDemand(client, generation);
    const inspection = new Map<GraphDirection, BranchInspection>();
    const directionChoices = new Map<string, GraphChoice[]>();
    const quick = new Map<string, QuickSource>();
    const retries = new Map<GraphDirection, BranchRead[]>();
    const result = {
      branches,
      reads,
      passive,
      inspection,
      directionChoices,
      quick,
      retries,
      cacheVersion,
    };
    if (!frame || staleError) return result;
    const ambiguous = unresolvedVisits(visits);
    const painted = choiceConnectors(frame.canvas);
    const priority = new Set([selected, ...(demand?.ids ?? []), ...visible]);
    for (const id of priority) {
      const item =
        frame.canvas.items.get(id) ?? (id === selected ? preview : undefined);
      if (item?.decision && id === selected) {
        const choices = new Map<string, GraphChoice>();
        retainContributions(frame.canvas, id, "down", choices);
        inspection.set("down", {
          rows: [...choices.values()].map((choice) => ({
            choice,
            connector: frame.graph.excluded?.has(choice.id)
              ? undefined
              : choiceConnector(painted, choice),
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
      const inspect = id === selected;
      const index = owners.findIndex((entry) => entry.id === id);
      const request = owners[index];
      const details = contexts[index];
      const source: QuickSource | undefined = request && {
        ...request,
        sections: new Map(),
        complete: new Set(),
        pending: details.isPending,
        error: details.error ?? undefined,
        retry: [],
      };
      if (source) quick.set(id, source);
      const owner = inspect
        ? activeTarget
        : (followVisit(visits, id)?.target ?? graphSubject(item)!);
      for (const direction of graphDirections) {
        const scan = scanVisits(
          client,
          root,
          item,
          direction,
          inspect || !!source,
          owner,
          inspect ? context.data : details?.data,
          inspect ? !!ambiguous : source?.ambiguous,
          inspect ? visits.active?.offer : undefined,
          !!source ||
            (inspect &&
              (direction === "up" ||
                selection?.kind === "choice" ||
                (!!initialPage && id === rootId))),
          inspect || source ? undefined : passive,
        );
        if (inspect && context.isPending) scan.pending = true;
        if (inspect && context.error) scan.error ??= context.error;
        const focused = new Set<string>();
        if (
          initialPage &&
          id === rootId &&
          subjectId(target) === evaluatedId &&
          inspect &&
          direction === "down" &&
          (scan.pending || scan.error)
        ) {
          for (const choice of branchChoices(
            item,
            {
              kind: "graph",
              direction: "outgoing",
              subject: owner,
              page: initialPage,
              offset: 0,
            },
            undefined,
            {
              owner,
              label: context.data?.label,
            },
          )) {
            focused.add(choice.id);
            if (!scan.choices.has(choice.id)) scan.choices.set(choice.id, choice);
          }
        }
        const operation = operations.get(actionKey(id, direction));
        const resolveRows = (choices: Map<string, GraphChoice>) => {
          if (
            inspect ||
            [...choices.values()].some(
              (choice) => choice.kind === "access" && choice.contribution,
            )
          )
            retainContributions(frame.canvas, id, direction, choices, subjectId(owner));
          if (inspect && direction === "down")
            retainFocusedGrants(frame.canvas, id, choices);

          return resolveChoices(
            id,
            direction,
            [...choices.values()]
              .map((candidate) => placedPrerequisite(frame.graph, candidate))
              .map((choice) => ({
                choice,
                connector: frame.graph.excluded?.has(choice.id)
                  ? undefined
                  : choiceConnector(painted, choice),
                via: frame.canvas.indirect?.get(choice.id),
              })),
          );
        };
        const rows = resolveRows(scan.choices);
        if (source) {
          const options = rows.filter((row) => !isComparison(row.choice));
          // Use the inspector's section order without fetching another catalog
          // for each member of a group.
          const sections = inspectorGroups(id, direction, frame.contents, [], options, {
            outcomePages: direction === "down" ? scan.outcomePages : undefined,
          });
          for (const section of sections) {
            if (
              !details.error &&
              !details.isPending &&
              ((!scan.pending && !scan.error) ||
                // The service returns schedules in full on page zero, even
                // when the surrounding record connection stream is paged.
                (section.rows.length > 0 &&
                  section.rows.every(
                    (row) =>
                      "choice" in row &&
                      row.choice.kind === "access" &&
                      !!row.choice.scheduleGroup,
                  )) ||
                (scan.requirementsComplete && section.kind === "prerequisites") ||
                (scan.graphComplete &&
                  owner.kind === "record" &&
                  section.rows.length &&
                  section.rows.every(
                    (row) =>
                      "choice" in row &&
                      row.choice.kind === "access" &&
                      row.choice.memberLevel === undefined &&
                      !row.choice.supplier,
                  )))
            )
              source.complete.add(section.key);
          }
          source.sections.set(
            direction,
            scan.pending || scan.error
              ? sections
              : sections.map(completedInspectorSection),
          );
          source.pending ||= scan.waiting;
          source.error ??= scan.error;
          source.retry.push(...scan.retries);
        }
        const additional = (row: (typeof rows)[number]) =>
          !row.connector && !row.represented && !row.via && !isComparison(row.choice);
        const expandable = rows.filter(additional).map(({ choice }) => choice);
        // Retain proven cues as the picker or inspector adopts a card.
        // Only full reads above supply editable rows and directional actions.
        let available = expandable.some(
          (choice) =>
            !(scan.pending || scan.error) ||
            choice.kind !== "access" ||
            choice.route.kind !== "offer",
        );
        if (
          !available &&
          (inspect || source) &&
          owner.kind === "record" &&
          (scan.pending || scan.error)
        ) {
          const cached = scanVisits(
            client,
            root,
            item,
            direction,
            false,
            owner,
            undefined,
            inspect ? !!ambiguous : source?.ambiguous,
            inspect ? visits.active?.offer : undefined,
            false,
            new DirectionDemand(client, generation),
          );
          available = resolveRows(cached.choices).some(
            (row) =>
              additional(row) &&
              (!cached.pending ||
                row.choice.kind !== "access" ||
                row.choice.route.kind !== "offer"),
          );
        }
        if (inspect) {
          inspection.set(direction, {
            rows,
            focused,
            outcomePages: scan.outcomePages,
            prerequisites: scan.prerequisites,
            choiceOverview: scan.choiceOverview,
            related: scan.related,
            qualifications: scan.qualifications,
            optionInstructions: scan.optionInstructions,
            pending: scan.waiting || context.isPending,
            error: scan.error,
          });
          retries.set(direction, scan.retries);
        }
        for (const read of scan.reads) reads.set(JSON.stringify(read.queryKey), read);

        const key = actionKey(id, direction);
        const readyToDraw =
          inspect && expandable.length > 0 && !scan.pending && !scan.error;
        if (readyToDraw) directionChoices.set(key, expandable);
        if (operation?.status === "pending") statuses.set(direction, operation);
        else if (operation?.status === "failed")
          statuses.set(direction, { ...operation, confirmed: true });
        else if (readyToDraw) statuses.set(direction, { status: "ready" });
        else if (available) statuses.set(direction, { status: "inspect" });
        else
          statuses.set(direction, {
            status: scan.pending || scan.error ? "checking" : "exhausted",
          });
      }
    }
    return result;
  }, [
    cacheVersion,
    generation,
    client,
    frame,
    operations,
    root,
    selected,
    staleError,
    visible,
    demand,
    owners,
    contexts,
    initialPage,
    selection,
    preview,
    rootId,
    activeTarget,
    context.data,
    context.isPending,
    context.error,
    evaluatedId,
    visits,
    target,
  ]);

  useLayoutEffect(() => {
    const owner = attachment.current;
    if (owner && context.error) invalidate(owner, context.error);
  }, [context.error, invalidate]);

  const { branches, reads, passive, inspection, directionChoices, retries } =
    branchState;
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

  const projection = useMemo(() => {
    if (!frame || !relationship) return;
    // A widened offer is a valid reading context before it has a card.
    // Include it for explanation only, leaving the drawing and Undo alone.
    const contents = frame.contents;
    if (
      preview &&
      relationship.kind === "choice" &&
      relationship.subject === selected
    ) {
      const items = new Map(contents.items).set(selected, preview);
      return projectConnection({ ...contents, items }, relationship);
    }
    return projectConnection(contents, relationship, connector);
  }, [connector, frame, preview, relationship, selected]);
  const relationshipState = useMemo(
    () =>
      readRelationship(client, root, projection, () =>
        graphDirections.flatMap(
          (direction) =>
            inspection.get(direction)?.rows.map(({ choice }) => choice) ?? [],
        ),
      ),
    [client, inspection, projection, root],
  );
  // A book may belong to an unselected card. Use that card's exact live
  // catalog and the same bounded evidence reads as a selected connection.
  const quickId = demand?.ids[0];
  const source = quickId ? branchState.quick.get(quickId) : undefined;
  const catalog = useMemo(
    () =>
      quickId && source && frame
        ? quickSections(
            quickId,
            source,
            frame.canvas.items,
            preview ? { id: selected, item: preview } : undefined,
          )
        : [],
    [frame, preview, quickId, selected, source],
  );
  const quickPreview = useMemo(() => {
    const request = demand?.preview;
    if (!request || !source || !frame || !quickId) return;
    const entry = catalog
      .flatMap((section) => section.entries)
      .find((row) => row.key === request.key);
    if (!entry) return;
    const { direction, row, preview: provisional } = entry.addition;
    const { contents } = frame;
    const projection = projectQuickConnection(
      provisional
        ? { ...contents, items: new Map(contents.items).set(quickId, provisional) }
        : contents,
      quickId,
      direction,
      row,
    );
    if (!projection) return;
    const evidence = readRelationship(client, root, projection, () =>
      [...source.sections.values()]
        .flat()
        .flatMap((section) =>
          section.rows.flatMap((r) => ("choice" in r ? [r.choice] : [])),
        ),
    );
    const explanation = explainConnection(projection, evidence);
    const showRule = quickConnection(row) || evidence.offers.length > 0;
    return {
      token: request.token,
      reads: evidence.reads,
      facts: {
        direction,
        explanation: showRule ? explanation : undefined,
        pending: evidence.pending,
        error: evidence.error,
        retry: () => {
          const owner = attachment.current;
          if (!owner || owner.stale) return;
          for (const read of evidence.retries)
            owner.retries.set(JSON.stringify(read.queryKey), {
              subject: quickId,
              previewToken: request.token,
              read,
            });
          refreshCache((n) => n + 1);
        },
      },
    };
  }, [catalog, client, demand, frame, quickId, root, source]);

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
        retry.previewToken
          ? retry.previewToken === quickPreview?.token
          : retry.subject === selected &&
            (!retry.relationship || sameRelationship(retry.relationship, relationship))
      )
        pending.set(id, retry.read);
      else owner.retries.delete(id);
    }
    for (const read of quickPreview?.reads ?? [])
      pending.set(JSON.stringify(read.queryKey), read);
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
    // The token identifies the latest layout even after it commits. Only
    // suspend background reads while a layout is actually in progress.
    if (owner.probing.size || owner.passive || layoutRequest?.status === "pending")
      return;
    const live = () => attachment.current === owner && !owner.stale;
    const request = passive.next(owner.failedDirections);
    let job: Promise<unknown> | undefined;
    if (request.visits.length) {
      job = loadDirections(client, request, live, owner.failedDirections);
    } else {
      for (const [id, read] of passive.repairs) {
        if (owner.repaired.has(id)) continue;
        owner.repaired.add(id);
        job = read.fetch(client, false);
        break;
      }
    }
    if (!job) return;
    owner.passive = job
      .then(
        () => {},
        (error: unknown) => invalidate(owner, error),
      )
      .finally(() => {
        owner.passive = undefined;
        if (live()) refreshCache((value) => value + 1);
      });
  }, [
    active,
    client,
    invalidate,
    layoutRequest?.status,
    passive,
    reads,
    relationship,
    relationshipState.reads,
    quickPreview,
    selected,
  ]);

  // Removing a branch while comparing two answers only cuts edges for
  // the active answer. A whole-direction action must not consume siblings.
  const activeCut = useMemo<GraphScope | undefined>(() => {
    if (!frame) return;
    const otherPath = [...frame.canvas.relations.values()].some(
      (edge) =>
        edge.source === selected &&
        edge.access?.some(
          (route) => route.path && subjectId(route.path.owner) !== evaluatedId,
        ),
    );
    // A broad draw has no explicit path. It still belongs to the broad
    // offer when a comparison is active on that same source.
    const item = frame.canvas.items.get(selected);
    if (!otherPath && (evaluatedId === selected || !item || !graphSubject(item)))
      return;
    return {
      key: evaluatedId,
      choices: inspection.get("down")?.rows.map((row) => row.choice) ?? [],
    };
  }, [frame, selected, evaluatedId, inspection]);
  const pruning = useMemo(() => {
    const actions = new Set<GraphAction>();
    if (frame && !preview) {
      for (const action of ["collapse-up", "collapse-down", "hide"] as const) {
        if (
          prune(
            frame,
            selected,
            action,
            action === "collapse-down" ? activeCut : undefined,
          )
        )
          actions.add(action);
      }
    }
    return actions;
  }, [frame, selected, activeCut, preview]);

  function select(id: string) {
    client.setQueryData<GraphVisitSnapshot>(key, (old) => {
      if (!old || old.staleError || !old.frame?.canvas.items.has(id)) return old;
      // Selecting a drawn member follows the same verified row as Follow.
      // After widening a filter the row can cover several drawn occurrences.
      const row = inspection
        .get("down")
        ?.rows.find(
          ({ choice, connector }) =>
            connector &&
            choice.kind === "access" &&
            choice.target === id &&
            choice.route.path?.evidence?.kind === "member",
        );
      const path = row?.choice.kind === "access" ? row.choice.route.path : undefined;
      return selectEntry(old, id, rootId, path);
    });
  }

  function prepareFollow(
    id: string,
    viewport: CardSize,
    entry: InspectorPosition,
    fullscreenTop?: number,
    path?: GraphPath,
  ) {
    const current = client.getQueryData<GraphVisitSnapshot>(key);
    const frame = current?.frame;
    const node = frame && displayedCard(frame.layout, id);
    if (!current || !frame || !node || current.staleError) return;
    const camera = currentCamera.current;
    rememberBookmark({ entry, fullscreenTop });
    const active = followVisit(current, id, path);
    // Following an offer opens a new pool visit. It can outlive the route
    // that opened it. Ordinary selection and comparisons do not do this.
    const retainPool =
      active?.target.kind === "pool" &&
      frame.graph.nodes.has(id) &&
      !frame.graph.comparisonRoots?.has(id);
    return {
      frame: retainPool ? { ...frame, graph: { ...frame.graph, support: id } } : frame,
      generation,
      selected: id,
      undo: current.undo,
      poolVisits: rememberPool(current, id),
      active,
      camera: camera && {
        ...camera,
        viewport: revealGraphCard(node, viewport, camera.viewport),
      },
      bookmark: {
        fullscreen: current.bookmark?.fullscreen,
        fullscreenTop,
        entry: {
          inspectorTop: 0,
          focus: { control: frame.canvas.items.get(id)?.label ?? node.data.label },
        },
      },
    } satisfies GraphVisitSnapshot;
  }

  function inspectPath(path: GraphPath) {
    client.setQueryData<GraphVisitSnapshot>(key, (old) => {
      if (!old?.frame || old.staleError || !old.frame.canvas.items.has(path.anchor))
        return old;
      const adjusted = selectEntry(old, path.anchor, rootId);
      return {
        ...adjusted,
        active: { anchor: path.anchor, target: path.owner, path: path.id },
        disclosures: undefined,
        bookmark: {
          fullscreen: adjusted.bookmark?.fullscreen,
          entry: { inspectorTop: 0 },
        },
      };
    });
  }

  function selectConnector(id?: string) {
    client.setQueryData<GraphVisitSnapshot>(key, (old) => {
      if (!old || old.staleError || (id && !old.frame?.canvas.relations.has(id)))
        return old;
      const selected = storeRelationship(
        old,
        id ? { kind: "connector", id } : undefined,
      );
      if (!id) return selected;
      const paths = old.frame?.canvas.relations
        .get(id)
        ?.access?.flatMap((r) => (r.path ? [r.path] : []));
      const path = paths?.[0];
      if (
        !path?.label ||
        paths?.some((candidate) => subjectId(candidate.owner) !== subjectId(path.owner))
      )
        return selected;
      return {
        ...selected,
        poolVisits: rememberPool(old),
        selected: path.anchor,
        active: {
          anchor: path.anchor,
          target: path.owner,
          path: paths?.length === 1 ? path.id : undefined,
        },
      };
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
        (!old.frame?.canvas.items.has(selected) && !preview)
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
    if (!frame && context.error) {
      void context.refetch();
      return;
    }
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
      const host = activeBody?.current ?? surface.current ?? document.body;
      const [next] = await Promise.all([
        arrange(
          model,
          host,
          orientation ?? before?.orientation ?? preferredOrientation,
          before,
          undefined,
          "reflow",
          layoutRequest?.status === "failed" || !!initialError,
          valid,
        ),
        before ? undefined : waitForWidth(host),
      ]);
      if (!valid()) return;
      if (!next) throw new GraphClearanceError();
      client.setQueryData<GraphVisitSnapshot>(key, (old) => ({
        ...old,
        generation,
        active: before ? old?.active : { anchor: next.graph.anchor, target },
        // Reflow only changes geometry. Commands queued for this exact
        // graph and placement still apply after the orientation switch.
        frame: {
          ...next,
          version: before?.version ?? next.version,
          layoutRevision: token,
        },
      }));
      setOperations(withoutLayoutFailures);
      if (orientation) rememberGraphOrientation(orientation);
      setInitialError(undefined);
      setLayoutRequest(undefined);
    });
    owner.queue = commit.catch(() => {
      if (valid()) setLayoutRequest({ orientation, status: "failed" });
    });
  }

  function retryInspection(direction: GraphDirection) {
    if (context.error) void context.refetch();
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
    wider = false,
  ) {
    const owner = attachment.current;
    const direction = action === "up" || action === "down" ? action : undefined;
    const operation = choice
      ? choiceOperationKey(id, choice)
      : actionKey(id, action, scope);
    if (!scope && action === "collapse-down") scope = activeCut;
    if (!owner || owner.stale || owner.requests.has(operation)) return;
    const additions = scope?.additions;
    const choices = !direction
      ? undefined
      : (additions?.flatMap(({ row }) => row.occurrences ?? [row.choice]) ??
        scope?.choices ??
        (choice ? [choice] : directionChoices.get(actionKey(id, action))));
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
    const issued = client.getQueryData<GraphVisitSnapshot>(key);
    const activeOwner = graphReadTarget(issued);
    // A single connection removed without confirmation can follow an
    // independent queued addition. Whole-card, group and confirmed cuts
    // must still match the exact drawing the user reviewed.
    const singleConnection =
      action === "remove" &&
      scope?.exact &&
      scope.uses?.length === 1 &&
      !scope.version &&
      !scope.groupSize;
    const cutVersion =
      scope?.version ??
      ((action === "remove" && !singleConnection) ||
      (!scope && (action === "collapse-up" || action === "collapse-down"))
        ? frame?.version
        : undefined);
    const applicable = (latest: GraphVisitSnapshot | undefined, frame: Frame) => {
      if (
        !valid() ||
        latest?.staleError ||
        latest?.generation !== generation ||
        latest.frame?.version !== frame.version
      )
        return false;
      if (cutVersion && frame.version !== cutVersion) return false;
      if (additions)
        return additions.every(({ id, owner }) => {
          const visit =
            (latest.selected ?? rootId) === id
              ? latest.active
              : followVisit(latest, id);
          const local = { ...latest, selected: id, active: visit };
          const resolved = graphInspectionTarget(local);
          return !!resolved && sameTarget(resolved, owner);
        });
      if (scope?.owner) {
        const candidate =
          (latest.selected ?? rootId) === id
            ? graphReadTarget(latest)
            : followVisit(latest, id)?.target;
        const item = latest.frame.canvas.items.get(id);
        const address = candidate ?? (item && graphSubject(item));
        return !!address && sameTarget(address, scope.owner);
      }
      // A shared reference is cut at its source even when the inspector
      // was opened from the target. The frame pins the exact clause.
      if (action === "remove" || (action === "collapse-down" && scope?.version))
        return true;
      if (
        !scope &&
        !choices?.some((choice) => choice.kind === "access" && choice.route.path)
      )
        return true;
      const target = graphReadTarget(latest);
      const item = latest.frame.canvas.items.get(id);
      return (
        (latest.selected ?? rootId) === id &&
        (target
          ? !!activeOwner && sameTarget(target, activeOwner)
          : !!item && !graphSubject(item))
      );
    };

    const commit = owner.queue.then(async () => {
      // Queue siblings can advance the frame before this operation starts.
      // Once started, a replacement visit must not receive the old layout.
      const saved = client.getQueryData<GraphVisitSnapshot>(key);
      const frame = saved?.frame;
      if (!frame || !applicable(saved, frame)) return;
      const current = () =>
        applicable(client.getQueryData<GraphVisitSnapshot>(key), frame);
      const target =
        frame.canvas.items.get(id) ?? (id === selected ? preview : undefined);
      if (!target) return;
      let graph = additions
        ? proposedBatch(frame, additions)
        : incoming
          ? expandGraphBranch(frame.graph, target, [incoming])
          : choices
            ? proposedAddition(frame, target, choices)
            : prune(frame, id, action, scope);
      if (!graph) return;
      // Never silently widen a queued edit that now needs confirmation.
      if (
        singleConnection &&
        frame.version !== issued?.frame?.version &&
        removalEffects(frame, graph, id, true).wider
      )
        return;
      if (choices?.some((c) => c.kind === "access" && c.route.path?.evidence)) {
        graph = await reconcilePaths(client, root, graph, generation, current);
        if (!current()) return;
      }
      if (preview && id === selected && !frame.canvas.items.has(id)) {
        // Drawing the widened collection turns the original offer back
        // into its supplier's branch. Only the separate collection is new.
        graph.support = frame.graph.anchor;
        graph.comparisonRoots = new Set([
          ...(frame.graph.comparisonRoots ?? [frame.graph.anchor]),
          id,
        ]);
      }
      const next = await arrange(
        graph,
        activeBody?.current ?? surface.current ?? document.body,
        frame.orientation,
        frame,
        id,
        direction ?? (action === "hide" ? "hide" : "collapse"),
        wider,
        current,
      );
      if (!current()) return;
      if (!next) {
        const retry = () => {
          const latest = client.getQueryData<GraphVisitSnapshot>(key);
          if (
            attachment.current !== owner ||
            owner.stale ||
            latest?.frame !== frame ||
            latest.staleError
          )
            return;
          if (
            !scope?.owner &&
            (latest.selected ?? rootId) !== id &&
            action !== "remove"
          )
            return;
          const target = graphReadTarget(latest);
          if (
            !scope?.owner &&
            activeOwner &&
            (!target || !sameTarget(activeOwner, target))
          )
            return;
          operate(id, action, beforeCommit, choice, incoming, scope, true);
        };
        throw new GraphClearanceError(wider ? undefined : retry, !!direction);
      }
      beforeCommit(frame, next);
      setOperations(withoutLayoutFailures);
      const camera = currentCamera.current;
      client.setQueryData<GraphVisitSnapshot>(key, (old) =>
        old && applicable(old, frame)
          ? applyGraphOperation(old, {
              before: frame,
              next,
              target: id,
              rootId,
              camera,
            })
          : old,
      );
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
    undo:
      saved.undo && !staleError
        ? () => {
            const owner = attachment.current;
            if (!owner || owner.stale) return;
            owner.requests.clear();
            owner.layoutToken = undefined;
            setOperations(idle);
            setLayoutRequest(undefined);
            client.setQueryData<GraphVisitSnapshot>(key, (old) => old?.undo ?? old);
          }
        : undefined,
    preview,
    ambiguous: unresolvedVisits(saved)?.map((a) => ({
      ...a,
      target: arrivalTarget(saved, a),
    })),
    arrival:
      frame?.canvas.items.get(selected) &&
      activeArrival(saved, frame.canvas.items.get(selected)!),
    chooseArrival: (a: Arrival) =>
      client.setQueryData<GraphVisitSnapshot>(
        key,
        (old) =>
          old && {
            ...old,
            active: {
              anchor: selected,
              offer: a.step.offer,
              target: arrivalTarget(old, a),
            },
          },
      ),
    activeTarget:
      preview ||
      (frame?.canvas.items.has(selected) &&
        graphSubject(frame.canvas.items.get(selected)!))
        ? activeTarget
        : undefined,
    context: context.data,
    inspectPath,
    recoverInitialIncoming,
    selected,
    select,
    prepareFollow,
    connector,
    paintedConnector:
      frame && connector ? displayedConnector(frame.layout, connector.id) : undefined,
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
    quick: branchState.quick,
    quickCatalog: catalog,
    quickPreview,
    generation,
    visitKey: key,
    prerequisites: inspection.get("up")?.prerequisites,
    removable: (id: string) => !!frame && removableCard(frame, id),
    batchPending: [...operations.values()].some((op) => op.status === "pending"),
    setDemand,
    lastFailure: [...operations.values()].find((op) => op.status === "failed"),
    retryQuick: (id: string) => {
      const owner = attachment.current;
      if (!owner || owner.stale) return;
      const context = contexts[owners.findIndex((o) => o.id === id)];
      if (context?.error) void context.refetch();
      for (const read of branchState.quick.get(id)?.retry ?? [])
        owner.retries.set(JSON.stringify(read.queryKey), { subject: selected, read });
      refreshCache((n) => n + 1);
    },
    propose: (id: string, action: GraphAction, scope?: GraphScope) =>
      frame &&
      prune(
        frame,
        id,
        action,
        scope ?? (action === "collapse-down" ? activeCut : undefined),
      ),
    choiceOperation: (choice: GraphChoice) =>
      operations.get(choiceOperationKey(selected, choice)),
    pruning,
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
    initialError: initialError ?? context.error ?? undefined,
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
