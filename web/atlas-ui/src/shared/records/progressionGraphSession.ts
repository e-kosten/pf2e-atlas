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
  ProgressionPathContextView,
  ProgressionChoiceSourcesView,
  ProgressionLinkView,
  ProgressionAccessPageView,
  ProgressionRequirementView,
} from "../../generated/atlas";
import { retainCommonNotes, mergeConsequences } from "./progressionGraphPaths";
import {
  graphReadTarget,
  arrivalTarget,
  graphInspectionTarget,
  followVisit,
  activeArrival,
  unresolvedVisits,
} from "./progressionGraphVisit";
import {
  isCollection,
  progressionContextQuery,
  sameTarget,
} from "./progressionContextQueries";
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
  graphNodeId,
  graphItemId,
  poolCard,
  intermediate,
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
  type GraphContents,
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
  choiceSourcePageQuery,
  choiceMembersQuery,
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
  undo?: GraphVisitSnapshot;
  generation?: string;
  active?: {
    offer?: string;
    anchor: string;
    target: ProgressionTarget;
    path?: string;
    preview?: GraphItem;
  };
  poolVisits?: ReadonlyMap<string, ProgressionTarget>;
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
  | BranchResponse
  | RequirementOverview
  | ChoiceOverview
  | ProgressionAccessPageView
  | ProgressionPathContextView
  | ProgressionChoiceSourcesView;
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

function rootTarget(root: ProgressionGraphRoot): ProgressionTarget {
  if (root.kind === "record")
    return {
      kind: "record",
      record_key: root.detail.selected.record_key,
      visit_scope: root.detail.visitScope,
    };
  return (
    root.subject ?? {
      ...root.overview.node.subject,
      visit_scope: root.overview.node.visit_scope,
    }
  );
}

/** A comparison shares only the immutable frame and camera. Its inspector
 * state belongs to the old evaluated target, including pending disclosures. */
// A card identifies its offer. Remember an inspected subset separately so
// selecting a sibling does not reset the level or alter the drawn evidence.
function rememberPool(saved: GraphVisitSnapshot, reopen?: string) {
  const visits = new Map(saved.poolVisits);
  const binding = saved.active;
  if (
    binding &&
    (binding.target.kind === "pool" || binding.target.kind === "choice") &&
    !binding.preview
  ) {
    if (subjectId(binding.target) === binding.anchor) visits.delete(binding.anchor);
    else visits.set(binding.offer ?? binding.anchor, binding.target);
  }
  if (reopen) visits.delete(reopen);
  return visits.size ? visits : undefined;
}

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
  return Boolean(
    saved?.frame &&
    saved.generation === detail.artifact_generation &&
    !saved.staleError,
  );
}
const idle: ReadonlyMap<string, Operation> = new Map();
const concurrentReads = 3;

function actionKey(id: string, action: GraphAction, scope?: GraphScope) {
  return JSON.stringify([id, action, scope?.key, scope?.choices.map((c) => c.id)]);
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
  if (owner === recordRoot.record.navigation.record_key)
    return recordRoot.result.prerequisites;
  // Child summaries do not carry an independent binding.
  if (!root.detail.visitScope)
    return recordRoot.prerequisite_branches?.find((child) => child.record_key === owner)
      ?.prerequisites;
}

function branchPageSource(
  root: ProgressionGraphRoot,
  direction: GraphDirection,
  offset: number,
  family: BranchFamily,
  subject: ProgressionTarget,
  initialProvider?: string,
) {
  const pathDirection = direction === "up" ? "incoming" : "outgoing";
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  if (subject.kind === "choice" || subject.kind === "pool") {
    if (root.kind === "choice" && subjectId(rootTarget(root)) === subjectId(subject)) {
      return { kind: "decision", overview: root.overview } as const;
    }
    return {
      kind: "query",
      read: readBranch(
        choiceOverviewQuery(subject.key, generation, subject.visit_scope, subject.kind),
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
    direction === "down" && family === "graph" && subject.visit_scope
      ? initialProvider
      : undefined,
  );
  return { kind: "query", read: readBranch(read) } as const;
}

export type BranchInspection = {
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

function providerLink(
  active: ProgressionChoiceSourcesView["entries"][number],
): ProgressionLinkView {
  return {
    ...active.choice,
    step: undefined,
    offer_maximum: undefined,
    role: "provider",
    subject: active.provider.subject,
    visit_scope: active.provider.visit_scope,
    title: active.provider.label,
    option_count: active.provider.option_count,
    qualifications: [...(active.choice.qualifications ?? [])],
  };
}

function decisionBranch(
  overview: ChoiceOverview,
  direction: GraphDirection,
): GraphBranchPage {
  const { node, options } = overview;
  const decisions =
    direction === "down"
      ? {
          direct_options: options ?? undefined,
          facts: node.facts,
          qualifications: node.qualifications,
        }
      : {
          choices: [],
        };
  return {
    kind: "graph",
    subject: node.subject,
    direction: direction === "down" ? "outgoing" : "incoming",
    offset: 0,
    page: { links: [], dependents: [], decisions },
  };
}

// A reverse source is the same occurrence as its forward action. Draw
// both real legs when the permission runs through an earlier decision.
export function providerChoice(
  item: GraphItem,
  row: ProgressionChoiceSourcesView["entries"][number],
  owner: ProgressionTarget,
): GraphChoice {
  const action = providerLink(row);
  const provider = graphNodeItem(row.provider);
  const source = graphItemId(provider)!;
  const step = row.choice.step;
  const same =
    row.choice.role !== "comparison" &&
    (step && item.step
      ? step.pool === item.step.pool
      : row.choice.visit_scope === owner.visit_scope);
  const comparison = same
    ? undefined
    : { ...linkItem(row.choice), sourceLabel: provider.label };
  const destination = comparison ?? item;

  function leg(
    from: GraphItem,
    to: GraphItem,
    offer: ProgressionLinkView,
    predecessor?: ProgressionLinkView,
  ): Extract<GraphChoice, { kind: "access" }> {
    const source = graphItemId(from)!;
    const target = graphItemId(to)!;
    const step = offer.step;
    const prior = predecessor?.step?.offer;
    const drawn =
      step &&
      to.origins?.find(
        ({ path }) =>
          path.anchor === source &&
          path.evidence?.kind === "offer" &&
          path.evidence.step.offer === step.offer &&
          path.evidence.predecessor === prior &&
          path.witness === offer.witness,
      );
    const id =
      drawn?.path.id ??
      (step
        ? JSON.stringify([
            source,
            target,
            step.offer,
            "offer",
            offer.witness,
            ...(prior ? [prior] : []),
          ])
        : JSON.stringify([source, target, offer.witness]));
    return {
      kind: "access",
      source,
      target,
      item: from,
      label: from.label,
      id,
      action,
      supplier: row,
      comparison: to === destination ? comparison : undefined,
      route: {
        kind: "build_link",
        role: "provider",
        id: offer.witness,
        label: "Available through",
        level: null,
        evidence: null,
        notes: offer.qualifications,
        path:
          drawn?.path ??
          (step
            ? {
                id,
                anchor: source,
                via: predecessor
                  ? undefined
                  : row.via
                    ? graphNodeItem(row.via)
                    : intermediate(step),
                owner: linkedTarget(predecessor ?? action),
                witness: offer.witness,
                answer: predecessor ? row.member : undefined,
                evidence: {
                  kind: "offer",
                  step,
                  predecessor: prior,
                  title: offer.title,
                  qualifications: offer.qualifications,
                  maximum: offer.offer_maximum,
                  label: provider.label,
                  target: linkedTarget(offer),
                  count: offer.option_count,
                },
              }
            : undefined),
      },
    };
  }
  if (!row.through) return leg(provider, destination, row.choice);
  const through = linkItem(row.through);
  const first = leg(provider, through, row.through);
  const second = leg(through, destination, row.choice, row.through);
  return {
    ...second,
    source,
    item: provider,
    label: provider.label,
    variants: [first, second],
  };
}

function scanBranch(
  client: QueryClient,
  root: ProgressionGraphRoot,
  item: GraphItem,
  direction: GraphDirection,
  inspect: boolean,
  families: readonly BranchFamily[] = branchFamilies(item),
  subject = graphSubject(item)!,
  context?: ProgressionPathContextView,
  arrival?: Arrival,
  traversal?: "drawn_consequences",
) {
  let prerequisites: readonly ProgressionRequirementView[] | undefined;
  const choices = new Map<string, GraphChoice>();
  const outcomePages: ProgressionGraphPageView[] = [];
  const reads: BranchRead[] = [];
  const retries: BranchRead[] = [];
  let error: Error | undefined;
  let pending = false;
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  let choiceOverview: ChoiceOverview | undefined;
  let options: ProgressionAccessPageView | undefined;
  let related: ProgressionLinkView[] | undefined;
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
      if (inspect || traversal || offset === 0) reads.push(read);
    }
  }
  function collect(page: GraphBranchPage) {
    for (const choice of branchChoices(
      item,
      page,
      (owner) =>
        rootSubjectScope(root, owner) ? undefined : knownPrerequisites(root, owner),
      {
        // Keep the exact visit for navigation. The edge witness identifies
        // the occurrence independently of the current level filter.
        owner: subject,
        arrival,
        providerLabel: choiceOverview?.active?.choice.step?.scheduled
          ? choiceOverview.active.choice.title
          : choiceOverview?.active?.provider.label,
        label: context?.label,
      },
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
      const source = branchPageSource(
        root,
        direction,
        offset,
        family,
        subject,
        (arrival ?? item.initial)?.step.provider,
      );
      let page: GraphBranchPage;
      if (source.kind === "overview") page = source.page;
      else {
        const value =
          source.kind === "decision" ? source.overview : cached(source.read, offset);
        if (!value) break;
        if ("result" in value) page = value.result;
        else if ("kind" in value && value.kind === "overview") {
          related = value.node.related;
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
        const decisions = page.page.decisions;
        options ??= decisions?.direct_options;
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
  // A scoped spell collection owns the provider and its alternatives.
  // An unbound capability retains the original incoming grant witnesses.
  const collection = isCollection(subject, context);
  if (collection && subject.kind === "requirement") {
    const members = cached(
      readBranch(
        choiceOverviewQuery(subject.key, generation, subject.visit_scope, subject.kind),
      ),
      0,
    );
    if (members && "kind" in members && members.kind === "choice_overview") {
      choiceOverview = members;
      if (direction === "down") {
        options = members.options ?? undefined;
        qualifications = [
          ...(qualifications ?? []),
          ...(members.node.qualifications ?? []),
        ];
      }
      collect(decisionBranch(members, direction));
    }
  }
  // A general spell capability already has incoming grant witnesses.
  // Its provider directory describes the same routes, with different keys.
  if (
    direction === "up" &&
    choiceOverview &&
    (subject.kind === "choice" ||
      subject.kind === "pool" ||
      (subject.kind === "requirement" && subject.visit_scope))
  ) {
    const seen = new Set<string>();
    const add = (row: ProgressionChoiceSourcesView["entries"][number]) => {
      const key =
        row.choice.step?.offer ??
        JSON.stringify([
          row.provider.subject,
          row.choice.witness,
          row.choice.visit_scope,
        ]);
      if (seen.has(key)) return;
      seen.add(key);
      const anchor = context?.anchor;
      const active = choiceOverview?.active?.choice;
      // A selector edit changes the members of the current visit. The
      // incoming leg still belongs to the original, unrestricted offer.
      const structural =
        anchor?.step &&
        anchor.step.pool === item.step?.pool &&
        row.choice.step?.offer === active?.step?.offer &&
        row.choice.step?.pool !== item.step?.pool;
      const choice = providerChoice(
        item,
        structural ? { ...row, choice: anchor } : row,
        context?.anchor ? linkedTarget(context.anchor) : subject,
      );
      choices.set(choice.id, choice);
    };
    if (choiceOverview.active) add(choiceOverview.active);
    let page: ProgressionChoiceSourcesView | undefined = choiceOverview.sources;
    while (page) {
      for (const row of page.entries) add(row);
      const offset: number | null | undefined = page.next_offset;
      if (offset == null) break;
      const response = cached(
        readBranch(choiceSourcePageQuery(subject, generation, offset)),
        offset,
      );
      if (!response || !("entries" in response)) break;
      if (response.next_offset != null && response.next_offset <= offset) {
        error = new Error("Invalid collection source continuation.");
        break;
      }
      page = response as ProgressionChoiceSourcesView;
    }
  }
  // A first decision page travels with the parent. Its cursor belongs to
  // that collection, independently of the enclosing connection stream.
  if (options && !traversal) {
    let offset = options.next_offset;
    while (offset != null) {
      const value = cached(
        readBranch(decisionPageQuery(subject, generation, options, offset)),
        offset,
      );
      if (!value || !("entries" in value)) break;
      const page = value as ProgressionAccessPageView;
      collect({
        kind: "graph",
        subject,
        direction: "outgoing",
        offset,
        page: {
          links: [],
          dependents: [],
          decisions: { direct_options: page },
        },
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
    related,
    qualifications,
    optionInstructions: options?.instructions,
    pending,
    error,
    reads,
    retries,
    prerequisites,
  };
}

// Scan visits separately before combining display rows. One failed read must
// not be interpreted as an absent benefit or an ineligible choice.
function scanVisits(
  client: QueryClient,
  root: ProgressionGraphRoot,
  item: GraphItem,
  direction: GraphDirection,
  inspect: boolean,
  owner: ProgressionTarget,
  context?: ProgressionPathContextView,
  ambiguous = false,
  activeOffer?: string,
) {
  const arrivals = item.arrivals ?? [];
  const current =
    arrivals.find((a) => sameTarget(a.target, owner)) ??
    arrivals.find((a) => a.step.offer === activeOffer);
  const scan = scanBranch(
    client,
    root,
    item,
    direction,
    inspect,
    branchFamilies(item),
    owner,
    context,
    current,
  );
  const compareMembers =
    ambiguous &&
    direction === "down" &&
    !!item.step &&
    [...scan.choices.values()].some(
      (c) => c.kind === "access" && c.route.path?.answer && c.route.notes?.length,
    );
  if (
    arrivals.length < 2 ||
    (!compareMembers && (item.step || owner.kind !== "record"))
  )
    return scan;
  const visited = new Set([subjectId(owner)]);
  for (const arrival of arrivals) {
    const address = subjectId(arrival.target);
    if (arrival === current || (visited.has(address) && owner.visit_scope)) continue;
    visited.add(address);
    const peer = scanBranch(
      client,
      root,
      item,
      direction,
      inspect,
      ["graph"],
      arrival.target,
      undefined,
      arrival,
    );
    scan.reads.push(...peer.reads);
    scan.retries.push(...peer.retries);
    scan.pending ||= peer.pending;
    scan.error ??= peer.error;
    if (compareMembers) {
      retainCommonNotes(scan.choices, peer.choices);
    } else {
      for (const [id, c] of peer.choices)
        if (!scan.choices.has(id)) scan.choices.set(id, c);
    }
  }
  if (!compareMembers && direction === "down")
    scan.choices = mergeConsequences(
      scan.choices.values(),
      scan.pending || scan.error ? [] : arrivals,
    );
  return scan;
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
      missing.set(member.path!.answer!, edge.target);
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
      graph = addGraphChoices(graph, item, verified) ?? graph;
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
    graph = addGraphChoices(graph, item, supported) ?? graph;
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
  path?: GraphPath,
): GraphVisitSnapshot {
  const next = storeRelationship(saved);
  if ((saved.selected ?? rootId) === id) return next;
  const poolVisits = rememberPool(saved);
  // The old inspector's focus and scroll position belong to its own entry.
  return {
    ...next,
    selected: id,
    poolVisits,
    active: followVisit(saved, id, path),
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
  const connector =
    selection?.kind === "connector"
      ? frame?.layout.edges.find(({ id }) => id === selection.id)
      : undefined;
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
    const ambiguous = unresolvedVisits(visits);
    const painted = choiceConnectors(frame.canvas);
    const priority = new Set([selected, ...visible]);
    for (const id of new Set([...priority, ...frame.canvas.items.keys()])) {
      const item =
        frame.canvas.items.get(id) ?? (id === selected ? preview : undefined);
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
      const inspect = id === selected;
      const owner = inspect
        ? activeTarget
        : (followVisit(visits, id)?.target ?? graphSubject(item)!);
      for (const direction of graphDirections) {
        const scan = scanVisits(
          client,
          root,
          item,
          direction,
          inspect,
          owner,
          inspect ? context.data : undefined,
          inspect && !!ambiguous,
          inspect ? visits.active?.offer : undefined,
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
        if (
          inspect ||
          [...scan.choices.values()].some(
            (choice) => choice.kind === "access" && choice.contribution,
          )
        )
          retainContributions(
            frame.canvas,
            id,
            direction,
            scan.choices,
            subjectId(owner),
          );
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
              !connector && !represented && !via && !isComparison(choice),
          )
          .map(({ choice }) => choice);
        if (inspect) {
          inspection.set(direction, {
            rows,
            focused,
            outcomePages: scan.outcomePages,
            choiceOverview: scan.choiceOverview,
            related: scan.related,
            qualifications: scan.qualifications,
            optionInstructions: scan.optionInstructions,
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
    const node = frame?.layout.nodes.find((candidate) => candidate.id === id);
    if (!current || !frame || !node || current.staleError) return;
    const camera = currentCamera.current;
    rememberBookmark({ entry, fullscreenTop });
    return {
      frame,
      generation,
      selected: id,
      undo: current.undo,
      poolVisits: rememberPool(current, id),
      active: followVisit(current, id, path),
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
      if (
        !old ||
        old.staleError ||
        (id && !old.frame?.layout.edges.some((edge) => edge.id === id))
      )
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
        generation,
        active: before ? old?.active : { anchor: next.graph.anchor, target },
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
  ) {
    const owner = attachment.current;
    const direction = action === "up" || action === "down" ? action : undefined;
    const operation = choice
      ? choiceOperationKey(id, choice)
      : actionKey(id, action, scope);
    if (!scope && action === "collapse-down") scope = activeCut;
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
    const activeOwner = graphReadTarget(client.getQueryData<GraphVisitSnapshot>(key));
    const current = () => {
      if (!valid()) return false;
      if (
        !scope &&
        !choices?.some((choice) => choice.kind === "access" && choice.route.path)
      )
        return true;
      const latest = client.getQueryData<GraphVisitSnapshot>(key);
      const target = graphReadTarget(latest);
      const item = latest?.frame?.canvas.items.get(id);
      return (
        (latest?.selected ?? rootId) === id &&
        (target
          ? !!activeOwner && sameTarget(target, activeOwner)
          : !!item && !graphSubject(item))
      );
    };

    const commit = owner.queue.then(async () => {
      if (!current()) return;
      const frame = client.getQueryData<GraphVisitSnapshot>(key)?.frame;
      const target =
        frame?.canvas.items.get(id) ?? (id === selected ? preview : undefined);
      if (!frame || !target) return;
      const painted = choiceConnectors(frame.canvas);
      let graph = incoming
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
      if (choices?.some((c) => c.kind === "access" && c.route.path?.evidence)) {
        graph = await reconcilePaths(client, root, graph, generation, current);
        if (!current()) return;
      }
      if (preview && id === selected && !frame.canvas.items.has(id)) {
        graph.comparisonRoots = new Set([
          ...(frame.graph.comparisonRoots ?? [frame.graph.anchor]),
          id,
        ]);
      }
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
        const nextSelected =
          next.canvas.items.has(selected) ||
          (old.active?.preview && !old.frame?.canvas.items.has(selected))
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
        const updated = staysSelected ? old : selectEntry(old, nextSelected, rootId);
        const chosen = updated.active?.path;
        const newCard = next.canvas.items.get(nextSelected);
        const priorOffer = updated.active?.offer;
        const supported =
          !priorOffer || newCard?.arrivals?.some((a) => a.step.offer === priorOffer);
        const retained =
          !chosen ||
          [...next.canvas.relations.values()].some((edge) =>
            edge.access?.some((route) => route.path?.id === chosen),
          );
        return {
          ...updated,
          undo: { ...old, undo: undefined, camera: currentCamera.current },
          poolVisits:
            updated.poolVisits &&
            new Map(
              [...updated.poolVisits].filter(
                ([anchor]) =>
                  next.canvas.items.has(anchor) ||
                  [...next.canvas.items.values()].some((card) =>
                    card.arrivals?.some((a) => a.step.offer === anchor),
                  ),
              ),
            ),
          active:
            !retained || !supported
              ? undefined
              : updated.active?.preview && next.canvas.items.has(updated.active.anchor)
                ? { ...updated.active, preview: undefined }
                : updated.active,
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
