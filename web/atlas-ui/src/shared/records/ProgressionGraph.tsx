import { isCollection } from "./progressionContextQueries";
import { ProgressionPoolLevel } from "./ProgressionLevelPicker";
import { ProgressionControls } from "./progressionContext";
import { supportingPaths } from "./progressionGraphPaths";
import { ChoiceSourceJump, SourceRecord } from "./ChoiceProgression";
import { opensOptions, Qualifications, ListLinks } from "./ProgressionListLinks";
import type { ProgressionTarget } from "../../app/progressionLocation";
import {
  progressionScrollBounds,
  progressionScrollOwner,
  progressionScroller,
  trackProgressionReading,
} from "./progressionScroller";
import { conditionRows } from "./progressionRequirements";
import { ProgressionInspectorGroup } from "./ProgressionInspectorGroup";
import { requirementPhrase } from "./progressionRequirementPresentation";
import {
  accessSelector,
  levelGroupFacts,
  qualificationDetails,
} from "./progressionAccessPresentation";
import { ProgressionAccessRows, type GroupState } from "./ProgressionAccessRows";
import { recordCaptions } from "./progressionRecordIdentity";
import { requirementChildren } from "./progressionRequirements";
import { ProgressionRelationshipIdentity, ReadRecord } from "./ProgressionRelationship";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { GraphPathChooser } from "./GraphPathChooser";
import { Button, Empty, Segmented, type TooltipProps } from "antd";
import {
  ArrowDown,
  ArrowRight,
  Plus,
  Minus,
  Info,
  LocateFixed,
  Maximize2,
  RotateCw,
  Undo2,
} from "lucide-react";
import {
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import type {
  ProgressionGraphPageView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  LoadingStatus,
  loadingFeedbackDelay,
  useDelayedLoading,
} from "../ui/LoadingStatus";
import { InlineIconButton } from "../ui/actions/InlineAction";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { AtlasModal } from "../ui/overlays/AtlasModal";
import type { RecordReferenceHandler } from "./PreparedContent";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { ReferenceHelpHost } from "./ReferenceHelpHost";
import {
  isJoin,
  contributionSegments,
  contributionEdgeId,
  graphNodeId,
  isComparison,
  graphSubject,
  type Arrival,
  linkedTarget,
  type GraphChoice,
  type GraphDirection,
  type GraphItem,
  subjectId,
  type GraphPath,
} from "./progressionGraphModel";
import {
  ProgressionGraphCanvas,
  restoreGraphCardFocus,
  type ConnectorSelectionOrigin,
  type ProgressionCanvasActions,
} from "./ProgressionGraphCanvas";
import {
  GraphClearanceError,
  canRestoreGraph,
  useOpeningInspection,
  useProgressionGraph,
  type BranchInspection,
  type BranchStatus,
  type GraphAction,
  type GraphScope,
  type GraphBookmark,
  type GraphVisitSnapshot,
  type Operation,
  type ProgressionGraphRoot,
} from "./progressionGraphSession";
import {
  ProgressionGrants,
  SpellListBrowse,
  SpellPoolLink,
} from "./ProgressionOutcomes";
import { ProgressionCasting } from "./ProgressionCasting";
import { memberRoleKey, contributionGroupKey } from "./progressionContributionGroups";
import { ContributionSubject, DecisionHeading } from "./ProgressionContributions";
import {
  inspectorGroups,
  contributionSections,
  duplicateContributionCommands,
  levelSections,
  sectionOptions,
  type InspectorSection,
  inspectorRowKey,
  completedInspectorSection,
  inspectorRowPresentation,
  inspectorRowNode,
  type InspectorRow,
} from "./progressionGraphInspection";
import {
  useInspectorBookmark,
  type InspectorPosition,
} from "./progressionInspectorBookmark";
import {
  AccessRequirements,
  ProgressionConnectionDetails,
} from "./ProgressionConnectionDetails";
import type { ExpansionFraming, GraphViewport } from "./progressionGraphCamera";
import type { GraphOrientation } from "./progressionGraphOrientation";
import { edgeStyle } from "./progressionGraphLayout";
import {
  connectionStyles,
  connectionTreatment,
  downstreamConnections,
  type ConnectionTreatment,
} from "./progressionGraphPresentation";
import { ProgressionError } from "./ProgressionError";
import {
  progressionQuery,
  choiceMembersQuery,
  progressionNeedsReload,
  progressionGraphIncomingQuery,
  progressionGraphRootQuery,
  recordProgressionGraphRoot,
  type ProgressionRecordRoot,
  type RequirementOverview,
} from "./recordExploreQueries";
import { sameSelection } from "../filters/linkPredicates";
import {
  ProgressionActivation,
  ProgressionSubjectLink,
} from "./ProgressionSubjectLink";
import {
  accessSection,
  isOptionSection,
  needsSectionFamily,
  optionRulesFor,
} from "./progressionSections";
import "./progressionGraph.css";

export { prepareProgressionGraph } from "./progressionGraphSession";

const layoutTooltipTrigger: TooltipProps["trigger"] = ["hover", "focus"];
const layoutOptions = (
  [
    { value: "left-to-right", name: "Left to right", Icon: ArrowRight },
    { value: "top-down", name: "Top down", Icon: ArrowDown },
  ] as const
).map(({ value, name, Icon }) => ({
  value,
  label: <span className="sr-only">{name}</span>,
  icon: <Icon size={16} aria-hidden="true" />,
  tooltip: { title: name, trigger: layoutTooltipTrigger },
}));

import type { ListTarget } from "./ProgressionListLayout";
type GraphProps = {
  listTarget?: ListTarget;
  initialPage?: ProgressionGraphPageView;
  workspace?: boolean;
  visit: string;
  surface: RefObject<HTMLDivElement | null>;
  getScroller: () => Element | null;
  onReaderJump?: () => void;
  onReference?: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
  onList: (event: MouseEvent<HTMLElement>) => void;
  onFollow: (snapshot: GraphVisitSnapshot, openOptions?: boolean) => string | void;
  onPrepared?: (error?: unknown, retry?: () => void) => void;
};

type Props = GraphProps & { detail: ProgressionRecordRoot };

export default function ProgressionGraph(props: Props) {
  const { detail, onReload, reloadLabel, onList, onPrepared } = props;
  const client = useQueryClient();
  const restoring = canRestoreGraph(client, props.visit, detail);
  const inheritedReference = useReferenceRecordNavigation();
  const onReference = props.onReference ?? inheritedReference;
  const { selected, artifact_generation: generation } = detail;
  const recordRoot = useQuery(
    progressionGraphRootQuery(selected.record_key, generation, detail.visitScope),
  );
  const graphAvailable =
    recordRoot.data &&
    detail.progression &&
    recordRoot.data.result.workspace_header.has_progression;
  const incoming = useQuery({
    ...progressionGraphIncomingQuery(
      selected.record_key,
      generation,
      detail.visitScope,
    ),
    enabled: detail.progression && graphAvailable !== false,
    retryOnMount: false,
  });
  const root = useMemo(
    () =>
      recordProgressionGraphRoot(
        detail,
        recordRoot.data,
        incoming.data?.result.page,
        incoming.isFetched,
      ),
    [detail, recordRoot.data, incoming.data, incoming.isFetched],
  );
  const error =
    recordRoot.error ??
    (onPrepared || progressionNeedsReload(incoming.error) ? incoming.error : null);
  const settledWithoutLayout = !!error || graphAvailable === false;
  const { error: rootError, refetch: retryRoot } = recordRoot;
  const { refetch: retryIncoming } = incoming;
  useLayoutEffect(() => {
    if (settledWithoutLayout && onPrepared) {
      onPrepared(error ?? undefined, () => {
        void (rootError ? retryRoot() : retryIncoming());
      });
    }
  }, [error, onPrepared, rootError, retryIncoming, retryRoot, settledWithoutLayout]);
  if (onPrepared && (settledWithoutLayout || (!restoring && !incoming.isFetched)))
    return null;
  if (error && (!restoring || progressionNeedsReload(error))) {
    return (
      <ProgressionError
        error={error}
        retry={() => void (rootError ? retryRoot() : retryIncoming())}
        onReload={onReload}
        reloadLabel={reloadLabel}
      />
    );
  }
  if (!recordRoot.data && !restoring)
    return <LoadingStatus label="Loading progression…" />;
  if (graphAvailable === false)
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description="No progression connections."
      >
        <Button onClick={onList}>Show list</Button>
      </Empty>
    );
  if (!restoring && !incoming.isFetched)
    return <LoadingStatus label="Loading progression paths…" />;
  const graph = (
    <GraphWorkspace
      {...props}
      onReference={onReference}
      root={root}
      inspectionError={!recordRoot.data ? error : null}
      retryInspectionData={() => void retryRoot()}
      incomingError={incoming.error}
      retryIncoming={async () => {
        const result = await retryIncoming();
        return result.isSuccess ? result.data.result.page : undefined;
      }}
    />
  );
  return onReference ? (
    graph
  ) : (
    <ReferenceHelpHost
      generation={detail.artifact_generation}
      visibleOwnerRecordKey={detail.record.record_key}
    >
      {graph}
    </ReferenceHelpHost>
  );
}

export function RequirementProgressionGraph({
  generation,
  overview,
  subject,
  ...props
}: GraphProps & {
  generation: string;
  overview: RequirementOverview | import("./recordExploreQueries").ChoiceOverview;
  subject?: ProgressionTarget;
}) {
  const root = useMemo<ProgressionGraphRoot>(
    () =>
      overview.kind === "choice_overview"
        ? { kind: "choice", generation, overview, subject }
        : { kind: "requirement", generation, overview, subject },
    [generation, overview, subject],
  );
  return <GraphWorkspace {...props} root={root} />;
}

function GraphWorkspace({
  root,
  listTarget,
  initialPage,
  workspace,
  visit,
  surface,
  getScroller,
  onReaderJump,
  onReference: readerReference,
  onReload,
  reloadLabel,
  onList,
  onFollow,
  onPrepared,
  inspectionError,
  retryInspectionData,
  incomingError,
  retryIncoming,
}: GraphProps & {
  root: ProgressionGraphRoot;
  inspectionError?: Error | null;
  retryInspectionData?: () => void;
  incomingError?: Error | null;
  retryIncoming?: () => Promise<ProgressionGraphPageView | undefined>;
}) {
  const activation = useContext(ProgressionActivation);
  const readerSelection = activation?.readerSelection;
  const inheritedReference = useReferenceRecordNavigation();
  const onReference = readerReference ?? inheritedReference;
  const graph = useProgressionGraph(root, visit, surface, !!onPrepared, initialPage);
  const { frame, selected, connector, relationship, layoutRequest } = graph;
  const [highlightKey, setHighlightKey] = useState<string>();
  const selectedRecord =
    graph.activeTarget?.kind === "record" ? graph.activeTarget.record_key : undefined;
  const selectionKey = graph.activeTarget ? subjectId(graph.activeTarget) : selected;
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  const needsFamily =
    !!selectedRecord &&
    graph.inspection
      .get("down")
      ?.rows.some(
        ({ choice }) => choice.kind === "access" && needsSectionFamily(choice.route),
      );
  const family = useQuery({
    ...progressionQuery(
      selectedRecord ?? "",
      root.kind === "record" ? root.detail.artifact_generation : root.generation,
      { kind: "family" },
      false,
      graph.activeTarget?.visit_scope,
    ),
    enabled: !!needsFamily,
  });
  const upstream = useOpeningInspection(selectionKey, graph.inspection.get("up"));
  const collection = isCollection(graph.activeTarget, graph.context);
  const showPreparedAnswers =
    !!graph.context?.controls?.length ||
    collection ||
    graph.activeTarget?.kind === "choice";
  const scanned = graph.inspection.get("down");
  const downstream = useOpeningInspection(
    selectionKey,
    scanned && needsFamily
      ? {
          ...scanned,
          pending: scanned.pending || family.isPending,
          error: scanned.error ?? family.error ?? undefined,
        }
      : scanned,
    showPreparedAnswers,
  );
  const relationshipKey = relationship?.id;
  const layoutPending = layoutRequest?.status === "pending";
  const preparationError =
    graph.staleError ?? (!frame && !layoutPending ? graph.initialError : undefined);
  const prepared = !!frame;
  useLayoutEffect(() => {
    if (preparationError) onPrepared?.(preparationError, graph.requestLayout);
    else if (prepared) onPrepared?.();
  }, [graph.requestLayout, onPrepared, preparationError, prepared]);
  const arrangingLayout = useDelayedLoading(layoutPending, layoutRequest);
  const [placement, setPlacement] = useState<{
    fullscreen: boolean;
    center?: GraphViewport;
    inlineHeight?: number;
  }>(() => ({ fullscreen: graph.bookmark?.fullscreen ?? false }));
  const fullscreenActive = useRef(placement.fullscreen);
  const ready = Boolean(frame && !onPrepared && !graph.staleError);
  // A graph can mount after the workspace has committed the visit. Consume
  // this one-time jump here so lazy loading cannot lose it or replay it on Back.
  const pendingTarget = useRef<
    (ListTarget & { subject?: string; keepCardFocus?: boolean }) | undefined
  >(listTarget);
  const takeGraphOptions = activation?.takeGraphOptions;
  useLayoutEffect(() => {
    if (ready && takeGraphOptions?.()) {
      pendingTarget.current = {
        section: "direct_options",
        explicit: true,
        subject: selected,
      };
    }
  }, [ready, selected, takeGraphOptions]);
  const inspecting =
    !inspectionError &&
    ((root.kind === "record" && !root.recordRoot) ||
      !!upstream?.pending ||
      !!downstream?.pending);
  const {
    scroller: entryScroller,
    rememberFocus: rememberEntryFocus,
    rememberLink: rememberEntryLink,
    snapshot: snapshotEntry,
    restoreOnReveal: restoreEntry,
    restoreAfterModalOpen: restoreEntryModalFocus,
    onScroll: onEntryScroll,
    acceptInput: acceptEntryInput,
  } = useInspectorBookmark(
    graph.bookmark?.entry,
    (entry) => graph.rememberBookmark({ entry }),
    ready && !relationship,
    inspecting,
    placement.fullscreen,
    selected,
    pendingTarget,
    onReaderJump,
  );
  const entryReading = useRef<ReturnType<typeof trackProgressionReading>>(undefined);
  useLayoutEffect(() => {
    if (!ready || relationshipKey || !entryScroller.current) return;
    const reading = trackProgressionReading(entryScroller.current, "inspector");
    entryReading.current = reading;
    return () => {
      entryReading.current = undefined;
      reading.disconnect();
    };
  }, [ready, selected, relationshipKey, placement.fullscreen, entryScroller]);
  const {
    scroller: detailScroller,
    rememberFocus: rememberDetailFocus,
    rememberLink: rememberDetailLink,
    snapshot: snapshotDetails,
    restoreAfterModalOpen: restoreDetailModalFocus,
    onScroll: onDetailScroll,
    acceptInput: acceptDetailInput,
  } = useInspectorBookmark(
    graph.bookmark?.details,
    (details) => graph.rememberBookmark({ details }),
    ready && Boolean(relationship),
    graph.relationshipPending,
    placement.fullscreen,
    relationshipKey,
  );
  const cameraIntent = useRef(0);
  const pendingExpansion = useRef<(ExpansionFraming & { version: symbol }) | undefined>(
    undefined,
  );
  const [expansionOverflow, setExpansionOverflow] = useState(false);
  const inspectorButton = useRef<HTMLButtonElement>(null);
  const backToGraphButton = useRef<HTMLButtonElement>(null);
  const layoutControl = useRef<HTMLDivElement>(null);
  const relayoutButton = useRef<HTMLButtonElement>(null);
  const readerReturn = useRef<{ scroller: Element; top: number } | undefined>(
    undefined,
  );
  const activeBody = useRef<HTMLDivElement>(null);
  const fullscreenScrollListener = useRef<AbortController>(null);
  const openingFullscreenBookmark = useRef(
    placement.fullscreen ? graph.bookmark : undefined,
  );
  useEffect(() => () => fullscreenScrollListener.current?.abort(), []);
  const canvasActions = useRef<ProgressionCanvasActions>(null);
  const fullscreenButton = useRef<HTMLButtonElement>(null);
  const inspectorOrigin = useRef<HTMLElement>(null);
  const inspectorHeading = useRef<HTMLHeadingElement>(null);
  const connectionHeading = useRef<HTMLHeadingElement>(null);
  const enterConnection = useRef<"keyboard" | "entry">(undefined);
  const entryBeforeConnection = useRef<InspectorPosition>(undefined);
  const returnToConnector = useRef<string>(undefined);
  const focusReturnedConnector = useRef<string>(undefined);
  const restoreConnectionJump = useRef<GraphBookmark["detailJump"]>(undefined);
  const focusInspector = useRef(false);
  const inspectDirection = useRef<GraphDirection>(undefined);
  useLayoutEffect(() => {
    if (!ready) return;
    const panel = activeBody.current;
    function cancel() {
      pendingTarget.current = undefined;
    }
    const controller = new AbortController();
    for (const type of ["pointerdown", "wheel", "keydown", "touchmove"]) {
      panel?.addEventListener(type, cancel, {
        signal: controller.signal,
        capture: true,
      });
    }
    return () => controller.abort();
  }, [ready]);
  useLayoutEffect(() => {
    const target = pendingTarget.current;
    if (!target || !ready || !frame) return;
    const subject = target.subject ?? graph.rootId;
    const choice = !!target.subject && target.section === "direct_options";
    if (
      choice &&
      (subject !== selected || relationship || graph.ambiguous || inspectionError)
    ) {
      pendingTarget.current = undefined;
      return;
    }
    if (!frame.canvas.items.has(subject)) {
      pendingTarget.current = undefined;
      return;
    }
    if (selected !== subject || relationship) {
      graph.select(subject);
      canvasActions.current?.focusCard(subject);
      return;
    }
    const panel = entryScroller.current;
    if (
      !panel ||
      (!choice &&
        !target.focus &&
        [...graph.inspection.values()].some((branch) => branch.pending)) ||
      (needsFamily && family.isPending)
    )
      return;
    const pane = progressionScrollOwner(panel);
    const stacked = pane !== panel;
    // A visible List heading is a hint for the side panel only. On a phone,
    // scrolling the reader to that heading would skip the drawing entirely.
    if (
      stacked &&
      (!target.explicit ||
        (target.keepCardFocus &&
          document.activeElement?.matches("[data-graph-node]:focus-visible")))
    ) {
      pendingTarget.current = undefined;
      return;
    }
    const find = (key: string) =>
      panel.querySelector<HTMLElement>(`[data-group-section="${CSS.escape(key)}"]`);
    const section = find(target.section);
    if (!section) {
      if (inspecting) return;
      pendingTarget.current = undefined;
      return;
    }
    const context = target.focus;
    const input =
      context &&
      find(
        contributionGroupKey({
          decision_id: context.decision,
          group_id: context.group,
        }),
      );
    if (
      context &&
      !input &&
      inspecting &&
      section.querySelector("button")?.getAttribute("aria-expanded") !== "false"
    )
      return;
    const member =
      context?.member &&
      input?.querySelector<HTMLElement>(
        `[data-contribution-route="${CSS.escape(context.member)}"]`,
      );
    const destination = member || input || section;
    const key = destination.dataset.groupKey;
    if (
      key &&
      destination.querySelector("button")?.getAttribute("aria-expanded") === "false"
    ) {
      graph.setDisclosure(key, true);
      return;
    }
    pendingTarget.current = undefined;
    acceptEntryInput();
    if (!target.keepCardFocus && (stacked || context || choice)) {
      const active = document.activeElement;
      if (
        !choice &&
        !context &&
        active !== document.body &&
        !active?.closest(".record-progression__mode")
      )
        return;
      const control =
        destination.querySelector<HTMLElement>(
          ':scope > .progression-graph__group-header [data-inspector-action="disclosure"], :scope > .progression-graph__choice-heading button',
        ) ?? destination;
      control.focus({ preventScroll: true });
    }
    const bounds = progressionScrollBounds(pane);
    const previous = destination.previousElementSibling;
    const start =
      choice && previous?.matches(".progression-path") ? previous : destination;
    const targetBounds = start.getBoundingClientRect();
    // Keep the surrounding headings visible if the group is already in view.
    if (
      targetBounds.top < bounds.top ||
      destination.getBoundingClientRect().bottom > bounds.bottom
    )
      pane.scrollBy(0, targetBounds.top - bounds.top);
    entryReading.current?.anchorAt(start);
  });
  const focusBeforeChange = useRef<{
    element: HTMLElement;
    card?: string;
    group?: string;
    direction?: GraphDirection;
  }>(null);

  useLayoutEffect(() => {
    const heading = inspectorHeading.current;
    if (heading && focusInspector.current) {
      focusInspector.current = false;
      heading.focus({ preventScroll: true });
    }
    if (
      inspectDirection.current &&
      focusInspectorSection(
        heading,
        inspectDirection.current,
        Boolean(inspectorOrigin.current),
      )
    )
      inspectDirection.current = undefined;
  }, [selected, relationshipKey, graph.inspection]);

  useEffect(() => {
    const focus = focusBeforeChange.current;
    if (!focus) return;
    const active = document.activeElement;
    if (active !== focus.element && active !== document.body) {
      focusBeforeChange.current = null;
      return;
    }
    if (focus.element.isConnected) return;
    focusBeforeChange.current = null;
    const card =
      focus.card &&
      [
        ...(activeBody.current?.querySelectorAll<HTMLButtonElement>(
          "[data-graph-node]",
        ) ?? []),
      ].find((node) => node.dataset.graphNode === focus.card);
    const action = focus.direction
      ? inspectorHeading.current
          ?.closest("aside")
          ?.querySelector<HTMLButtonElement>(`[data-expand="${focus.direction}"]`)
      : null;
    const groupAction =
      focus.group &&
      activeBody.current?.querySelector<HTMLButtonElement>(
        `[data-group-key="${CSS.escape(focus.group)}"] button`,
      );
    if (card) restoreGraphCardFocus(card);
    else
      (groupAction || action || inspectorHeading.current)?.focus({
        preventScroll: true,
      });
  }, [frame, graph.branches]);

  function registerCameraIntent() {
    cameraIntent.current++;
    pendingExpansion.current = undefined;
    setExpansionOverflow(false);
  }

  function consumeExpansion(version: symbol) {
    const request = pendingExpansion.current;
    if (
      request?.version !== version ||
      fullscreenActive.current !== placement.fullscreen
    )
      return;
    pendingExpansion.current = undefined;
    return request;
  }

  function inspectorOuterScroller() {
    return placement.fullscreen
      ? activeBody.current?.closest(".ant-modal-body")
      : getScroller();
  }

  function showInspector(direction?: GraphDirection, origin?: HTMLElement) {
    const heading =
      direction || !relationship ? inspectorHeading.current : connectionHeading.current;
    if (!heading) return;
    if (direction) inspectDirection.current = direction;
    const stacked = Boolean(inspectorButton.current?.getClientRects().length);
    if (stacked && (!relationship || direction))
      inspectorOrigin.current = origin ?? inspectorButton.current;
    const scroller = inspectorOuterScroller();
    if (
      relationship &&
      !direction &&
      scroller &&
      graph.bookmark?.detailJump?.fullscreen !== placement.fullscreen
    ) {
      graph.rememberBookmark({
        detailJump: { fullscreen: placement.fullscreen, top: scroller.scrollTop },
      });
    }
    if (placement.fullscreen) {
      registerCameraIntent();
      heading.scrollIntoView({ block: "nearest" });
      heading.focus({ preventScroll: true });
      return;
    }
    if (direction && inspectorButton.current?.getClientRects().length === 0) {
      heading.focus({ preventScroll: true });
      return;
    }
    if (!scroller) return;
    onReaderJump?.();
    registerCameraIntent();
    if (readerReturn.current?.scroller !== scroller)
      readerReturn.current = { scroller, top: scroller.scrollTop };
    const { top } = progressionScrollBounds(scroller);
    scroller.scrollTop += heading.getBoundingClientRect().top - top - 12;
    heading.focus({ preventScroll: true });
  }

  useLayoutEffect(() => {
    if (relationship && enterConnection.current && connectionHeading.current) {
      const fromKeyboard = enterConnection.current === "keyboard";
      enterConnection.current = undefined;
      if (fromKeyboard && inspectorButton.current?.getClientRects().length)
        showInspector();
      else {
        connectionHeading.current.focus({ preventScroll: true });
        connectionHeading.current.scrollIntoView?.({ block: "nearest" });
      }
    }
    if (!relationship && focusReturnedConnector.current) {
      const id = focusReturnedConnector.current;
      focusReturnedConnector.current = undefined;
      if (!canvasActions.current?.focusConnectorControl(id, { reveal: false }))
        relayoutButton.current?.focus({ preventScroll: true });
    }
    if (!relationship && restoreConnectionJump.current) {
      const { fullscreen, top } = restoreConnectionJump.current;
      restoreConnectionJump.current = undefined;
      const scroller = inspectorOuterScroller();
      if (scroller && fullscreen === placement.fullscreen) {
        // A short connection can leave a reader offset waiting for more
        // height. Its observer must not override this explicit return.
        if (!fullscreen) onReaderJump?.();
        scroller.scrollTop = top;
      }
    }
    // Opening sets an explicit target once, independently of live data updates.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [relationship, relationshipKey]);

  useLayoutEffect(() => {
    const body = activeBody.current;
    if (!workspace || !ready || placement.fullscreen || !body) return;

    const controls = [inspectorButton.current, backToGraphButton.current];
    let owner = controls.find((control) => control === document.activeElement);
    const listeners = new AbortController();
    const options = { signal: listeners.signal };
    document.addEventListener(
      "focusin",
      (event) => {
        owner = controls.find((control) => control === event.target);
      },
      options,
    );
    document.addEventListener(
      "focusout",
      (event) => {
        if (
          owner &&
          event.target === owner &&
          (event.relatedTarget || owner.getClientRects().length)
        )
          owner = undefined;
      },
      options,
    );
    document.addEventListener(
      "pointerdown",
      (event) => {
        if (!(event.target instanceof Node) || !owner?.contains(event.target))
          owner = undefined;
      },
      { ...options, capture: true },
    );

    // The stacked body grows on every continuation. Only a change in the
    // space available to the reader should bring a focused control back.
    const pane = progressionScroller(body);
    let width = body.clientWidth;
    let height = pane?.clientHeight;
    const observer = new ResizeObserver(() => {
      if (body.clientWidth === width && pane?.clientHeight === height) return;
      width = body.clientWidth;
      height = pane?.clientHeight;
      const focused = document.activeElement;
      // The browser may have already cleared focus when the breakpoint hid the button.
      if (
        owner &&
        !owner.getClientRects().length &&
        (focused === owner || focused === document.body)
      ) {
        const fallback = relayoutButton.current;
        owner = undefined;
        fallback?.scrollIntoView({ block: "nearest" });
        fallback?.focus({ preventScroll: true });
      } else if (
        focused instanceof HTMLElement &&
        body.contains(focused) &&
        focused.closest(".progression-graph__toolbar, .progression-graph__inspector")
      ) {
        focused.scrollIntoView({ block: "nearest" });
      }
    });
    observer.observe(body);
    if (pane) observer.observe(pane);
    return () => {
      observer.disconnect();
      listeners.abort();
    };
  }, [workspace, ready, placement.fullscreen]);

  function returnToGraph() {
    const origin = inspectorOrigin.current;
    const trigger =
      workspace && !placement.fullscreen
        ? [origin, inspectorButton.current, relayoutButton.current].find(
            (control) => control?.getClientRects().length,
          )
        : origin?.isConnected
          ? origin
          : inspectorButton.current;
    inspectorOrigin.current = null;
    if (!trigger) return;
    if (!placement.fullscreen) onReaderJump?.();
    registerCameraIntent();
    const previous = readerReturn.current;
    readerReturn.current = undefined;
    const jump = relationship && graph.bookmark?.detailJump;
    if (jump && jump.fullscreen === placement.fullscreen) {
      const scroller = inspectorOuterScroller();
      if (scroller) scroller.scrollTop = jump.top;
      graph.rememberBookmark({ detailJump: undefined });
    } else if (previous?.scroller === getScroller())
      previous.scroller.scrollTop = previous.top;
    trigger.scrollIntoView({ block: "nearest" });
    trigger.focus({ preventScroll: true });
  }

  function opensChoice(id: string) {
    if (!frame) return false;
    const item = frame.canvas.items.get(id);
    return (
      item &&
      graphSubject(item)?.kind !== "record" &&
      [...frame.canvas.relations.values()].some(
        (edge) =>
          edge.target === id &&
          // An authored feature may split the offer into two drawn edges.
          // The offer still identifies the source that opened it.
          edge.access?.some(
            ({ path }) =>
              path?.evidence?.kind === "offer" &&
              (edge.source === selected || path.anchor === selected),
          ),
      )
    );
  }

  function select(id: string, fromCard = false) {
    if (selected === id && !relationship) return;
    registerCameraIntent();
    entryBeforeConnection.current = undefined;
    returnToConnector.current = undefined;
    focusReturnedConnector.current = undefined;
    restoreConnectionJump.current = undefined;
    focusInspector.current = false;
    if (fromCard && opensChoice(id))
      pendingTarget.current = {
        section: "direct_options",
        explicit: true,
        subject: id,
        keepCardFocus: true,
      };
    graph.select(id);
  }

  function follow(id: string, trigger: HTMLElement, path?: GraphPath) {
    const viewport = activeBody.current?.querySelector(".progression-graph__viewport");
    if (!viewport) return;
    const snapshot = graph.prepareFollow(
      id,
      { width: viewport.clientWidth, height: viewport.clientHeight },
      snapshotEntry(trigger),
      placement.fullscreen ? inspectorOuterScroller()?.scrollTop : undefined,
      path,
    );
    if (snapshot) {
      const openOptions = !!opensChoice(id);
      const visit = onFollow(snapshot, openOptions);
      if (visit && openOptions) activation?.requestGraphOptions?.(visit);
    }
  }

  function rememberFullscreenScroll(open: boolean) {
    fullscreenScrollListener.current?.abort();
    const scroller = open ? inspectorOuterScroller() : null;
    if (!scroller) return;
    const opening = openingFullscreenBookmark.current;
    openingFullscreenBookmark.current = undefined;
    if (opening?.fullscreenTop != null) scroller.scrollTop = opening.fullscreenTop;
    if (relationship) restoreDetailModalFocus(opening?.details?.focus);
    else restoreEntryModalFocus(opening?.entry?.focus);
    const listener = new AbortController();
    fullscreenScrollListener.current = listener;
    scroller.addEventListener(
      "scroll",
      () => graph.rememberBookmark({ fullscreenTop: scroller.scrollTop }),
      { passive: true, signal: listener.signal },
    );
  }

  function rememberConnectionOrigin(trigger?: HTMLElement, canvasId?: string) {
    if (trigger || !relationship) {
      const saved = snapshotEntry(trigger);
      entryBeforeConnection.current = saved;
      graph.rememberBookmark({ entry: saved });
    }
    returnToConnector.current = canvasId;
    graph.rememberBookmark({ returnConnector: canvasId });
  }

  function closeConnection(restoreFocus = true) {
    if (!relationship) return;
    const saved = entryBeforeConnection.current ?? graph.bookmark?.entry;
    const canvasId = returnToConnector.current ?? graph.bookmark?.returnConnector;
    if (saved)
      restoreEntry({
        ...saved,
        focus: restoreFocus && !canvasId ? saved.focus : undefined,
      });
    if (restoreFocus) {
      if (canvasId) focusReturnedConnector.current = canvasId;
      else if (!saved?.focus) focusInspector.current = true;
    }
    entryBeforeConnection.current = undefined;
    returnToConnector.current = undefined;
    enterConnection.current = undefined;
    restoreConnectionJump.current = graph.bookmark?.detailJump;
    if (restoreConnectionJump.current) readerReturn.current = undefined;
    graph.selectConnector();
  }

  function selectConnector(id?: string, origin?: ConnectorSelectionOrigin) {
    if (!id) {
      closeConnection(false);
      return;
    }
    if (id === connector?.id) return;
    registerCameraIntent();
    rememberConnectionOrigin(undefined, origin === "keyboard" ? id : undefined);
    enterConnection.current = origin === "keyboard" ? "keyboard" : undefined;
    graph.selectConnector(id);
  }

  function focusEndpoint(id: string) {
    registerCameraIntent();
    canvasActions.current?.focusCard(id);
    const viewport = activeBody.current?.querySelector(".progression-graph__viewport");
    viewport?.scrollIntoView({ block: "nearest" });
    const card = viewport?.querySelector<HTMLButtonElement>(
      `[data-graph-node="${CSS.escape(id)}"]`,
    );
    if (card) restoreGraphCardFocus(card);
  }

  function operate(
    id: string,
    action: GraphAction,
    trigger: HTMLElement,
    choice?: GraphChoice,
    scope?: GraphScope,
  ) {
    if (trigger.hasAttribute("data-direction")) select(id);
    const expanding = action === "up" || action === "down";
    if (!expanding) registerCameraIntent();
    const intent = cameraIntent.current;
    const hadFocus = document.activeElement === trigger;
    graph.operate(
      id,
      action,
      (before, after) => {
        if (expanding && intent === cameraIntent.current) {
          // Several queued commits can reach the canvas in a single React render.
          const queued = pendingExpansion.current;
          pendingExpansion.current = {
            version: after.version,
            anchor: id,
            before: queued?.before ?? before.layout,
          };
        }
        // Drawing a focused incoming member opens its exact group. Keep a
        // bulk draw across unrelated groups on the original subject.
        const focusedChoice =
          choice ?? (scope?.choices.length === 1 ? scope.choices[0] : undefined);
        if (
          intent === cameraIntent.current &&
          action === "up" &&
          focusedChoice?.kind === "access" &&
          focusedChoice.contribution &&
          after.canvas.items.has(focusedChoice.source)
        ) {
          const { contribution, source, route } = focusedChoice;
          pendingTarget.current = {
            subject: source,
            section: accessSection(route, false, undefined, focusedChoice.fromLink).key,
            focus: {
              decision: contribution.decision_id,
              group: contribution.group_id,
              member: route.id,
            },
            explicit: true,
          };
          return;
        }
        const active = document.activeElement;
        const focused =
          active === document.body && hadFocus
            ? trigger
            : active instanceof HTMLElement
              ? active
              : undefined;
        if (!focused || !activeBody.current?.contains(focused)) return;
        const card = focused
          .closest(".progression-graph__node")
          ?.querySelector<HTMLButtonElement>("[data-graph-node]");
        if (focused === trigger && trigger.hasAttribute("data-direction") && card) {
          restoreGraphCardFocus(card);
          return;
        }
        const fold = focused.dataset.collapse;
        focusBeforeChange.current = {
          element: focused,
          group: focused.closest<HTMLElement>("[data-group-key]")?.dataset.groupKey,
          card: card?.dataset.graphNode,
          direction: fold === "up" || fold === "down" ? fold : undefined,
        };
      },
      choice,
      undefined,
      scope,
    );
  }

  function transfer(fullscreen: boolean) {
    registerCameraIntent();
    const body = activeBody.current;
    const frame = body?.querySelector(".progression-graph__viewport");
    const camera = graph.getCamera()?.viewport;
    const center =
      frame && camera
        ? {
            x: (frame.clientWidth / 2 - camera.x) / camera.zoom,
            y: (frame.clientHeight / 2 - camera.y) / camera.zoom,
            zoom: camera.zoom,
          }
        : undefined;
    fullscreenActive.current = fullscreen;
    graph.rememberBookmark(
      relationship
        ? { fullscreen, fullscreenTop: undefined, details: snapshotDetails() }
        : { fullscreen, fullscreenTop: undefined, entry: snapshotEntry() },
    );
    setPlacement({
      fullscreen,
      center,
      inlineHeight: fullscreen ? body?.getBoundingClientRect().height : undefined,
    });
  }

  function showReference(
    event: MouseEvent<HTMLElement>,
    record: RecordNavigationView,
    landing?: RecordNavigationView,
  ) {
    if (!onReference || !isPrimaryActivation(event)) return;
    event.preventDefault();
    registerCameraIntent();
    const trigger = event.currentTarget;
    const rememberLink = trigger.closest(
      '[data-progression-inspector-layer="connection"]',
    )
      ? rememberDetailLink
      : rememberEntryLink;
    const linkKey = rememberLink(trigger);
    onReference(record.record_key, trigger, record, landing, {
      kind: "progression-graph",
      linkKey,
      rememberHandoff: () => rememberLink(trigger),
    });
  }

  if (onPrepared) return null;

  if (graph.staleError)
    return (
      <ProgressionError
        error={graph.staleError}
        onReload={onReload}
        reloadLabel={reloadLabel}
      />
    );
  function requestLayout(orientation?: GraphOrientation) {
    registerCameraIntent();
    graph.requestLayout(orientation);
  }

  function retryLayout() {
    const orientation = layoutRequest?.orientation;
    if (frame && !orientation) {
      relayoutButton.current?.focus({ preventScroll: true });
    } else {
      const index = layoutOptions.findIndex(
        ({ value }) => value === (orientation ?? graph.orientation),
      );
      const options =
        layoutControl.current?.querySelectorAll<HTMLInputElement>(
          'input[type="radio"]',
        );
      options?.[index]?.focus({ preventScroll: true });
    }
    requestLayout(orientation);
  }

  const layoutChoice = (
    <Segmented<GraphOrientation>
      ref={layoutControl}
      className="progression-graph__orientation"
      aria-label="Graph layout"
      options={layoutOptions}
      value={(layoutPending && layoutRequest.orientation) || graph.orientation}
      onChange={requestLayout}
    />
  );
  const layoutProgress = layoutRequest?.orientation
    ? "Switching layout…"
    : "Arranging graph…";
  const layoutFeedback = arrangingLayout ? (
    layoutProgress
  ) : layoutRequest?.status === "failed" ? (
    <>
      Layout failed.{" "}
      <Button type="link" aria-label="Retry layout" onClick={retryLayout}>
        Retry
      </Button>
    </>
  ) : expansionOverflow ? (
    <>
      More entries off screen
      <span className="sr-only">. See the selected entry.</span>
    </>
  ) : null;

  if (!frame) {
    if (!graph.initialError)
      return <LoadingStatus label="Arranging progression graph…" />;
    return (
      <div className="progression-graph__recovery">
        {graph.initialError instanceof GraphClearanceError ? (
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description="Graph could not be drawn."
          />
        ) : (
          <ProgressionError error={graph.initialError} />
        )}
        {layoutChoice}
        <div className="progression-graph__recovery-actions">
          <Button onClick={retryLayout} disabled={layoutPending}>
            Retry
          </Button>
          <Button onClick={onList}>Show list</Button>
        </div>
        <span role="status">
          {arrangingLayout && layoutProgress}
          {layoutRequest?.status === "failed" && "Layout failed."}
        </span>
      </div>
    );
  }
  const statuses = graph.branches.get(selected);
  const { contents, layout } = frame;
  const item =
    graph.preview ??
    contents.items.get(selected) ??
    contents.items.get(frame.graph.anchor)!;
  const navigation = item.navigation;
  const headerHasRecord =
    !placement.fullscreen &&
    !connector &&
    selected === graph.rootId &&
    root.kind === "record" &&
    navigation &&
    sameSelection(navigation, root.detail.selected);
  const alreadyReading =
    readerSelection && navigation && sameSelection(navigation, readerSelection);
  const activeTarget = graph.activeTarget;
  const pivot = !connector && selected !== graph.rootId && activeTarget;
  const paths = new Map<string, GraphPath>();
  for (const edge of frame.canvas.relations.values()) {
    if (
      connector
        ? edge.id !== connector.id
        : edge.target !== selected && edge.source !== selected
    )
      continue;
    for (const route of edge.access ?? []) {
      const path = route.path;
      if (path?.label) paths.set(subjectId(path.owner), path);
    }
  }
  const directions = ["up", "down"] as const;
  const activeProvider = upstream?.choiceOverview?.active;
  const optionSource =
    (activeTarget?.kind === "choice" || collection) &&
    !graph.ambiguous &&
    downstream?.choiceOverview?.options
      ? activeProvider
      : undefined;
  const instructions = [
    ...(downstream?.optionInstructions ?? []),
    ...(downstream?.choiceOverview?.options
      ? (downstream.choiceOverview.node.qualifications ?? [])
      : []),
  ];
  const optionRules = optionRulesFor(optionSource?.choice, graph.context, instructions);
  const sourceName = graph.ambiguous
    ? undefined
    : (graph.arrival?.label ?? activeProvider?.provider.label);
  const through = sourceName && "Through " + sourceName;
  const qualifications = new Set(
    graph.ambiguous
      ? item.qualifications
      : [
          ...(downstream?.qualifications ?? item.qualifications ?? []),
          ...(collection ? (activeProvider?.choice.qualifications ?? []) : []),
        ],
  );
  if (through) qualifications.delete(through);
  for (const rule of optionSource?.choice.qualifications ?? [])
    qualifications.delete(rule);
  for (const instruction of instructions) qualifications.delete(instruction);
  for (const arrival of item.arrivals ?? [])
    qualifications.delete("Through " + arrival.label);
  const countsDiffer =
    item.arrivals?.some((a) => !!a.count) &&
    new Set(item.arrivals.map((a) => a.count)).size > 1;
  const jumpToDirection = {
    up: () => focusInspectorSection(inspectorHeading.current, "up"),
    down: () => focusInspectorSection(inspectorHeading.current, "down"),
  };
  const pathButtons = paths.size > 0 && (
    <div
      className="progression-graph__paths"
      role="group"
      aria-label={connector ? "Connection paths" : "Drawn paths"}
    >
      {[...paths].map(([key, path]) => (
        <Button
          key={key}
          size="small"
          aria-pressed={selectionKey === key}
          onClick={() => {
            graph.inspectPath(path);
            focusInspector.current = true;
          }}
        >
          {path.label}
        </Button>
      ))}
    </div>
  );
  const hiding = graph.operation("hide");
  const groups = {
    up: inspectorGroups(
      selected,
      "up",
      contents,
      layout.edges,
      upstream?.rows ?? [],
    ).map((section) =>
      upstream && !upstream.pending && !upstream.error
        ? completedInspectorSection(section)
        : section,
    ),
    down: inspectorGroups(
      selected,
      "down",
      contents,
      layout.edges,
      downstream?.rows ?? [],
      {
        family: family.data?.result,
        outcomePages: downstream?.outcomePages,
        optionInstructions: graph.ambiguous ? undefined : optionRules,
      },
    ).map((section) =>
      downstream && !downstream.pending && !downstream.error
        ? completedInspectorSection(section)
        : section,
    ),
  };
  const controls = activeTarget && !graph.ambiguous && (
    <ProgressionControls
      key="path-controls"
      graph
      target={activeTarget}
      generation={generation}
    />
  );
  const editable = !!graph.context?.controls?.length || !!graph.context?.levels?.length;
  const highlight =
    highlightKey && !relationship
      ? highlightGroup(groups, selected, highlightKey)
      : !relationship
        ? supportingPaths(frame.canvas, selected)
        : undefined;
  const { explanation } = graph;

  function openRowDetails(
    row: InspectorRow,
    direction: GraphDirection,
    trigger: HTMLElement,
  ) {
    rememberConnectionOrigin(trigger);
    enterConnection.current = "entry";
    if ("choice" in row) graph.selectRelationship(direction, inspectorRowKey(row));
    else if (row.connector) graph.selectConnector(row.connector);
  }

  function inspectBranch(id: string, direction: GraphDirection, trigger: HTMLElement) {
    select(id);
    showInspector(direction, trigger);
    if (
      id === selected &&
      !relationship &&
      focusInspectorSection(
        inspectorHeading.current,
        direction,
        Boolean(inspectorOrigin.current),
      )
    )
      inspectDirection.current = undefined;
  }

  const rowHandlers = {
    generation,
    ambiguous: graph.ambiguous,
    currentOffer: !graph.ambiguous ? activeProvider?.choice.step?.offer : undefined,
    subject: item,
    tracedMember: graph.context?.traced_member,
    visibleNotes: new Set([...qualifications, ...(optionRules ?? [])]),
    onShow: (
      choice: GraphChoice,
      direction: GraphDirection,
      trigger: HTMLElement,
      scope?: GraphScope,
    ) => operate(selected, direction, trigger, choice, scope),
    inspectableNode: (row: InspectorRow, direction: GraphDirection) => {
      const id = inspectorRowNode(row, direction);
      const peer = id && frame.canvas.items.get(id);
      return id && id !== selected && peer && !isJoin(peer) ? id : undefined;
    },
    onUnpin: (choice: GraphChoice, trigger: HTMLElement) =>
      operate(selected, "unpin", trigger, choice, {
        key: choice.id,
        choices: [choice],
      }),
    onRemove: (choice: GraphChoice, trigger: HTMLElement) =>
      operate(
        selected,
        choice.kind === "access" && choice.supplier ? "collapse-up" : "collapse-down",
        trigger,
        choice,
        {
          key: choice.id,
          choices: [choice],
        },
      ),
    onFollow: follow,
    onDetails: openRowDetails,
    onReference: showReference,
    operationFor: graph.choiceOperation,
  };

  const rankStep = (section: InspectorSection) =>
    section.kind === "previous_rank" || section.kind === "rank_increase";
  const renderSection = (
    section: InspectorSection,
    direction: GraphDirection,
    complete: boolean,
    single: boolean,
    useGroups: boolean,
  ) => (
    <GraphSection
      key={section.key}
      section={section}
      direction={direction}
      graph={graph}
      complete={complete}
      single={single}
      grouped={useGroups}
      onHighlight={setHighlightKey}
      operate={operate}
      introduction={
        section.kind === "direct_options" &&
        !graph.ambiguous && (
          <>
            {optionSource && (
              <ChoiceSourceJump source={optionSource} onShow={jumpToDirection.up} />
            )}
            {activeTarget && graph.context?.levels?.length ? (
              <ProgressionPoolLevel target={activeTarget} context={graph.context} />
            ) : null}
          </>
        )
      }
      rowHandlers={rowHandlers}
      onReload={onReload}
      reloadLabel={reloadLabel}
    />
  );

  const canvas = (
    <ProgressionGraphCanvas
      layout={layout}
      orientation={frame.orientation}
      frameVersion={frame.version}
      layoutRevision={frame.layoutRevision}
      consumeExpansion={consumeExpansion}
      layoutControl={layoutChoice}
      toolbar={
        <>
          <div className="progression-graph__feedback">
            {/* Keep the drawable viewport stable as feedback appears. */}
            <span aria-hidden="true" className="progression-graph__feedback-measure">
              Switching layout…
            </span>
            <span aria-hidden="true" className="progression-graph__feedback-measure">
              Arranging graph…
            </span>
            <span aria-hidden="true" className="progression-graph__feedback-measure">
              Layout failed. Retry
            </span>
            <span aria-hidden="true" className="progression-graph__feedback-measure">
              More entries off screen
            </span>
            <span role="status">{layoutFeedback}</span>
          </div>
          <div className="progression-graph__toolbar-actions">
            <Button
              ref={inspectorButton}
              type="link"
              className="progression-graph__inspector-jump"
              onClick={() => showInspector()}
            >
              Jump to details
            </Button>
            <PaneIconButton
              label="Undo graph change"
              icon={<Undo2 size={16} />}
              disabled={!graph.undo}
              onClick={() => graph.undo?.()}
            />
            <PaneIconButton
              ref={relayoutButton}
              label="Re-layout"
              icon={<RotateCw size={16} aria-hidden="true" />}
              aria-disabled={layoutPending}
              onClick={() => {
                if (!layoutPending) requestLayout();
              }}
            />
            {!placement.fullscreen && (
              <PaneIconButton
                ref={fullscreenButton}
                label="Open fullscreen graph"
                icon={<Maximize2 size={16} />}
                onClick={() => transfer(true)}
              />
            )}
          </div>
        </>
      }
      ref={canvasActions}
      selected={selected}
      connector={connector}
      highlight={highlight}
      getCamera={graph.getCamera}
      initialCenter={placement.center}
      keepCenterOnResize={!placement.fullscreen}
      branches={graph.branches}
      onVisible={(ids) => {
        if (fullscreenActive.current === placement.fullscreen) graph.setVisible(ids);
      }}
      onExpand={(id, direction, trigger, inspect) =>
        inspect
          ? inspectBranch(id, direction, trigger)
          : operate(id, direction, trigger)
      }
      onSelect={(id) => select(id, true)}
      onSelectConnector={selectConnector}
      onCameraInput={registerCameraIntent}
      onExpansionOverflow={setExpansionOverflow}
      onCamera={(camera, settled) => {
        if (fullscreenActive.current === placement.fullscreen)
          graph.updateCamera(camera, settled);
      }}
    />
  );
  const details = (
    <aside
      className="progression-graph__inspector"
      aria-label="Selected graph entry"
      data-progression-inspector-layer="entry"
      onFocusCapture={(event) => {
        if (!event.currentTarget.contains(event.target)) return;
        if (event.target.closest('[data-progression-inspector-layer="connection"]'))
          rememberDetailFocus(event.target);
        else rememberEntryFocus(event.target);
      }}
      onPointerDownCapture={(event) => {
        if (
          !(event.target instanceof Element) ||
          !event.currentTarget.contains(event.target)
        )
          return;
        if (
          (event.target as Element).closest(
            '[data-progression-inspector-layer="connection"]',
          )
        )
          acceptDetailInput();
        else acceptEntryInput();
      }}
      onWheelCapture={(event) => {
        if (
          !(event.target instanceof Element) ||
          !event.currentTarget.contains(event.target)
        )
          return;
        if (
          (event.target as Element).closest(
            '[data-progression-inspector-layer="connection"]',
          )
        )
          acceptDetailInput();
        else acceptEntryInput();
      }}
    >
      <div
        className="progression-graph__identity"
        data-header-record={headerHasRecord || undefined}
        hidden={!!explanation}
      >
        <h4 ref={inspectorHeading} tabIndex={-1}>
          {item.label}
        </h4>
        {!explanation && (item.identity || item.level != null || item.rank != null) && (
          <div className="progression-graph__meta">
            {[
              item.identity?.kind,
              item.rank != null
                ? "Rank " + item.rank
                : item.level != null
                  ? "Level " + item.level
                  : undefined,
              item.identity?.source,
            ]
              .filter(Boolean)
              .join(" · ")}
          </div>
        )}
        {through && !optionSource && (
          <div className="progression-graph__meta">{through}</div>
        )}
        {(graph.ambiguous || countsDiffer) && (
          <div
            className="progression-graph__paths"
            role="group"
            aria-label="Drawn paths"
          >
            {(graph.ambiguous ?? item.arrivals)?.map((a) => (
              <Button
                type="link"
                size="small"
                key={a.step.offer}
                aria-pressed={a === graph.arrival}
                onClick={() => graph.chooseArrival(a)}
              >
                {a.label}
                {countsDiffer && a.count != null
                  ? " · " + a.count + (a.count === 1 ? " option" : " options")
                  : ""}
              </Button>
            ))}
          </div>
        )}
        <Qualifications notes={[...qualifications]} />
        {!graph.ambiguous && <ListLinks links={downstream?.related} />}
        <div className="progression-graph__identity-actions">
          {!explanation && <SpellListBrowse action={item.spellSearch} />}
          {item.decision && (
            <Button
              type="link"
              size="small"
              onClick={(event) =>
                follow(
                  graphNodeId(item.decision!.provider),
                  event.currentTarget,
                  paths.size === 1 ? paths.values().next().value : undefined,
                )
              }
            >
              Follow {item.decision.provider.label}
            </Button>
          )}
          {pivot &&
            (graph.ambiguous ? (
              <GraphPathChooser
                content={graph.ambiguous.map((a) => (
                  <ProgressionSubjectLink
                    key={a.step.offer}
                    subject={a.target}
                    mode="graph"
                    label={item.label}
                  >
                    {a.label}
                  </ProgressionSubjectLink>
                ))}
              >
                <Button size="small" type="link">
                  Explore from here
                </Button>
              </GraphPathChooser>
            ) : (
              <ProgressionSubjectLink subject={pivot} mode="graph" label={item.label}>
                Explore from here
              </ProgressionSubjectLink>
            ))}
          {!connector && navigation && !alreadyReading && (
            <AtlasLink
              className="progression-graph__read-record"
              {...recordDestination({
                recordKey: navigation.record_key,
                selection: navigation,
              })}
              onClick={(event) => showReference(event, navigation)}
            >
              Read record
            </AtlasLink>
          )}
          <Button
            ref={backToGraphButton}
            type="text"
            className="progression-graph__inspector-jump"
            onClick={returnToGraph}
          >
            Back to graph
          </Button>
        </div>
      </div>
      {explanation && connector && pathButtons}
      <div className="progression-graph__inspector-body">
        <div
          className="progression-graph__entry-layer"
          inert={Boolean(explanation)}
          aria-hidden={explanation ? true : undefined}
          data-covered={explanation ? "" : undefined}
        >
          <div
            className="progression-graph__inspector-nav"
            role="group"
            aria-label="Connection directions"
          >
            {groups.up.length > 0 &&
              groups.down.length > 0 &&
              directions.map((direction) => (
                <Button
                  key={direction}
                  type="link"
                  size="small"
                  onClick={jumpToDirection[direction]}
                >
                  {direction === "up" ? "Incoming" : "Outgoing"}
                </Button>
              ))}
          </div>
          <div
            className="progression-graph__sections"
            ref={entryScroller}
            data-inspecting={inspecting || undefined}
            onScroll={onEntryScroll}
          >
            {inspectionError && retryInspectionData && (
              <section
                className="progression-graph__requirements"
                aria-label="Connection details"
              >
                <ProgressionError error={inspectionError} retry={retryInspectionData} />
              </section>
            )}
            {!inspectionError &&
              selected === graph.rootId &&
              incomingError &&
              retryIncoming && (
                <section
                  className="progression-graph__requirements"
                  aria-label="Initial incoming connections"
                >
                  <ProgressionError
                    error={incomingError}
                    retry={() => {
                      if (
                        document.activeElement?.closest(
                          '[aria-label="Initial incoming connections"]',
                        )
                      ) {
                        const anchor =
                          activeBody.current?.querySelector<HTMLButtonElement>(
                            `[data-graph-node="${CSS.escape(graph.rootId)}"]`,
                          );
                        if (anchor) restoreGraphCardFocus(anchor);
                      }
                      const intent = cameraIntent.current;
                      void graph.recoverInitialIncoming(
                        retryIncoming,
                        (before, after) => {
                          if (intent === cameraIntent.current) {
                            pendingExpansion.current = {
                              version: after.version,
                              anchor: graph.rootId,
                              before: pendingExpansion.current?.before ?? before.layout,
                            };
                          }
                        },
                      );
                    }}
                  />
                </section>
              )}
            {!editable && controls}
            {!explanation && pathButtons}
            {(["up", "down"] as const).map((direction) => {
              const rank = groups[direction].find(rankStep);
              if (!rank) return null;
              const branch = graph.inspection.get(direction);
              return (
                <div
                  key={rank.key}
                  className="progression-graph__requirements"
                  data-inspector-direction={direction}
                  tabIndex={-1}
                >
                  {renderSection(
                    rank,
                    direction,
                    !!branch && !branch.pending && !branch.error,
                    false,
                    true,
                  )}
                </div>
              );
            })}
            {directions.map((direction) => {
              const inspection = inspectionError
                ? undefined
                : direction === "up"
                  ? upstream
                  : downstream;
              const sections = groups[direction].filter(
                (section) => !rankStep(section),
              );
              const withControls = editable && direction === "down";
              if (
                !withControls &&
                !sections.length &&
                groups[direction].length &&
                !inspection?.pending &&
                !inspection?.error
              )
                return null;
              if (item.decision && direction === "up") return null;
              const single = sections.length === 1;
              const providersOnly =
                single &&
                (sections[0].kind === "providers" ||
                  sections[0].kind === "skill_choices");
              const action = direction === "up" ? "collapse-up" : "collapse-down";
              const complete = !!inspection && !inspection.pending && !inspection.error;
              const bulk =
                direction === "down" &&
                complete &&
                inspection.rows.some((r) => !r.connector && !isComparison(r.choice));
              const all: GraphScope = {
                key: "downstream",
                choices:
                  inspection?.rows
                    .filter((r) => !isComparison(r.choice))
                    .map((r) => r.choice) ?? [],
              };
              const expanding = graph.operation(direction, all);
              const useGroups =
                groups[direction].length > 1 ||
                sections.some((group) => contributionSections(group).length > 0) ||
                (single &&
                  (direction === "down" || providersOnly) &&
                  sections[0].rows.length > 1);
              const count =
                single && complete
                  ? sectionOptions(sections[0].rows, direction).rowCount
                  : undefined;
              const title = single
                ? sections[0].title
                : direction === "up"
                  ? sections.length > 1
                    ? "Incoming connections"
                    : "Prerequisites"
                  : "Downstream connections";
              // Keep the picker mounted in this direction, including while
              // the first group arrives and when an answer removes the last.
              const rows: React.ReactNode[] = sections.map((section) =>
                renderSection(section, direction, complete, single, useGroups),
              );
              if (withControls && graph.ambiguous) {
                rows.unshift(
                  <GraphPathChooser
                    key="choose"
                    content={graph.ambiguous.map((a) => (
                      <Button
                        type="text"
                        key={a.step.offer}
                        onClick={() => graph.chooseArrival(a)}
                      >
                        {a.label}
                      </Button>
                    ))}
                  >
                    <Button size="small" type="link">
                      {graph.context?.levels?.length
                        ? "Change feat level"
                        : "Edit path"}
                    </Button>
                  </GraphPathChooser>,
                );
              } else if (withControls) {
                const index = sections.findIndex(isOptionSection);
                rows.splice(index < 0 ? rows.length : index, 0, controls);
                // Only an empty result needs a standalone level picker. While
                // loading, wait for its permanent home in the Options header.
                if (
                  complete &&
                  activeTarget &&
                  graph.context?.levels?.length &&
                  !sections.some((s) => s.kind === "direct_options")
                )
                  rows.push(
                    <ProgressionPoolLevel
                      key="levels"
                      target={activeTarget}
                      context={graph.context}
                    />,
                  );
              }
              return (
                <DirectionSection
                  key={direction}
                  title={title}
                  direction={direction}
                  controlLabel={
                    direction === "down" && collection
                      ? "members"
                      : providersOnly
                        ? "access providers"
                        : direction === "up" && sections.length > 1
                          ? "incoming connections"
                          : undefined
                  }
                  branch={statuses?.get(direction)}
                  inspection={inspection}
                  count={count}
                  sectionKey={single && !useGroups ? sections[0].key : undefined}
                  hasRows={withControls || !!sections.length}
                  grouped={useGroups && single}
                  expandAll={bulk}
                  bulkOperation={expanding}
                  retry={() => {
                    graph.retryInspection(direction);
                    if (direction === "down" && needsFamily && family.error)
                      void family.refetch();
                  }}
                  collapsible={complete && graph.pruning.has(action)}
                  operation={graph.operation(action)}
                  operate={(action, trigger) =>
                    operate(
                      selected,
                      action,
                      trigger,
                      undefined,
                      action === "down" && bulk ? all : undefined,
                    )
                  }
                  onReload={onReload}
                  reloadLabel={reloadLabel}
                >
                  {rows}
                </DirectionSection>
              );
            })}
          </div>
          {(graph.pruning.has("hide") || hiding) && (
            <div className="progression-graph__actions">
              <Button
                type="text"
                size="small"
                loading={
                  hiding?.status === "pending" ? { delay: loadingFeedbackDelay } : false
                }
                onClick={(event) => operate(selected, "hide", event.currentTarget)}
              >
                Hide other branches
              </Button>
              {hiding?.status === "failed" && <GraphActionError error={hiding.error} />}
            </div>
          )}
        </div>
        {explanation && (
          <ProgressionConnectionDetails
            key={relationshipKey}
            explanation={explanation}
            heading={connectionHeading}
            scroller={detailScroller}
            pending={graph.relationshipPending}
            error={graph.relationshipError}
            retry={graph.retryRelationship}
            close={() => closeConnection()}
            onScroll={onDetailScroll}
            onSelectEndpoint={focusEndpoint}
            onReference={showReference}
          />
        )}
      </div>
    </aside>
  );
  const treatments = new Set(layout.edges.map(connectionTreatment));
  const hasLegend = treatments.size > 0;
  const legend = (
    <div
      className="progression-graph__legend"
      role={hasLegend ? "group" : undefined}
      aria-label={hasLegend ? "Connection legend" : undefined}
      tabIndex={placement.fullscreen && treatments.size > 1 ? 0 : undefined}
    >
      {(Object.keys(connectionStyles) as ConnectionTreatment[])
        .filter((kind) => treatments.has(kind))
        .map((kind) => (
          <LegendItem key={kind} kind={kind} />
        ))}
    </div>
  );

  return (
    <section
      className={
        workspace
          ? "progression-graph progression-graph--workspace"
          : "progression-graph"
      }
      aria-label="Progression graph"
    >
      <div
        className="progression-graph__body"
        ref={placement.fullscreen ? undefined : activeBody}
        style={{ minHeight: placement.inlineHeight }}
      >
        <div className="progression-graph__canvas">
          {!placement.fullscreen && canvas}
        </div>
        {!placement.fullscreen && details}
      </div>
      <AtlasModal
        title="Progression graph"
        open={placement.fullscreen}
        layout="document"
        width="100%"
        className="progression-graph-modal"
        destroyOnHidden
        footer={null}
        onCancel={() => transfer(false)}
        afterOpenChange={rememberFullscreenScroll}
        afterClose={() => fullscreenButton.current?.focus({ preventScroll: true })}
      >
        {placement.fullscreen && (
          <div className="progression-graph progression-graph--fullscreen">
            {legend}
            <div className="progression-graph__body" ref={activeBody}>
              <div className="progression-graph__canvas">{canvas}</div>
              {details}
            </div>
          </div>
        )}
      </AtlasModal>
      {!placement.fullscreen && hasLegend && legend}
    </section>
  );
}

function GraphSection({
  section,
  direction,
  graph,
  complete,
  single,
  grouped,
  onHighlight: setHighlightKey,
  operate,
  rowHandlers,
  introduction,
  onReload,
  reloadLabel,
}: {
  section: InspectorSection;
  direction: GraphDirection;
  graph: ReturnType<typeof useProgressionGraph>;
  complete: boolean;
  single: boolean;
  grouped: boolean;
  onHighlight: (key?: string) => void;
  operate: (
    id: string,
    action: GraphAction,
    trigger: HTMLElement,
    choice?: GraphChoice,
    scope?: GraphScope,
  ) => void;
  introduction?: ReactNode;
  rowHandlers: Omit<Parameters<typeof InspectionRows>[0], "rows" | "direction">;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const { selected } = graph;
  const action = direction === "up" ? "collapse-up" : "collapse-down";
  return renderGroup(section);
  function renderGroup(group: InspectorSection, level = false): ReactNode {
    const levels = !grouped || level ? [] : levelSections(group);
    const inputs = level ? [] : contributionSections(group);
    const decisions = new Set(inputs.map((input) => input.contribution.decision_id));
    const ordinaryGrants = group.grants?.filter(
      ({ id, table }) => table || !decisions.has(id),
    );
    const first = group.rows[0];
    const context = group.contribution;
    const start =
      inputs.length > 0 && direction === "down" && group.kind !== "contributes_to";
    const key = JSON.stringify([selected, direction, group.key]);
    const traced = graph.context?.traced_member;
    const open =
      graph.disclosures?.get(key) ??
      (!!context ||
        !level ||
        section.rows.length <= 10 ||
        (!!traced &&
          group.rows.some(
            (row) =>
              "choice" in row &&
              row.choice.kind === "access" &&
              row.choice.route.path?.answer === traced,
          )));
    const duplicate =
      open && inputs.length > 0
        ? duplicateContributionCommands(group.rows, inputs)
        : undefined;
    const sameScope =
      open && inputs.length === 1 && group.rows.length === inputs[0].rows.length;
    const { total, shown, choices, display } = sectionOptions(group.rows, direction);
    // The visible row can draw its own path. Keep removal on the group,
    // and keep the draw command available when the row is collapsed.
    const singleMember = context && open && total === 1;
    const scope = { key: group.key, choices };
    const inputPath =
      direction === "up" &&
      first &&
      "choice" in first &&
      first.choice.kind === "access" &&
      first.choice.route.path?.label
        ? first.choice.route.path.label
        : context?.input.visit_scope
          ? graph.frame?.canvas.items.get(graphNodeId(context.input))?.visitLabel
          : undefined;
    const label = context
      ? [context.provider.label + " with " + context.input.label, inputPath]
          .filter(Boolean)
          .join(" · ")
      : level
        ? `${section.title}, ${group.title}`
        : group.title;
    const adding = graph.operation(direction, scope);
    const removing = graph.operation(action, scope);
    const error =
      adding?.status === "failed"
        ? adding.error
        : removing?.status === "failed"
          ? removing.error
          : undefined;
    const some = group.rows.some(
      (row) =>
        !!row.connector &&
        !("choice" in row && row.choice.kind === "access" && row.choice.comparison),
    );
    const missing = group.rows.some(
      (row) =>
        "choice" in row &&
        !row.connector &&
        !(row.choice.kind === "access" && row.choice.comparison),
    );
    const canRemove =
      complete &&
      some &&
      ((choices.length > 0 &&
        choices.every(
          (choice) => choice.kind === "access" && choice.route.kind !== "reference",
        )) ||
        graph.canCollapse(action, scope));
    return (
      <section
        key={key}
        aria-label={single && !level ? undefined : label}
        className={
          !grouped
            ? undefined
            : level
              ? "progression-graph__level"
              : "progression-graph__branch-rows"
        }
        data-group-key={grouped ? key : undefined}
        data-group-section={group.key}
        tabIndex={!grouped && group.kind === "direct_options" ? -1 : undefined}
      >
        {grouped && error && (
          <GraphActionError
            error={error}
            onReload={onReload}
            reloadLabel={reloadLabel}
          />
        )}
        <ProgressionInspectorGroup
          label={label}
          title={group.title}
          subject={
            context && (
              <ContributionSubject
                facts={inputPath ? [inputPath] : undefined}
                record={
                  group.kind === "contributes_to" ? context.provider : context.input
                }
              />
            )
          }
          grouped={grouped}
          open={open}
          total={complete && !sameScope && !singleMember ? total : undefined}
          rowCount={
            complete && !sameScope && !singleMember ? display.length : undefined
          }
          shown={shown}
          drawLabel={
            direction === "down" && isCollection(graph.activeTarget, graph.context)
              ? "Draw members"
              : undefined
          }
          toggle={() => graph.setDisclosure(key, !open)}
          highlight={(active) => setHighlightKey(active ? key : undefined)}
          draw={
            complete && missing && ((!duplicate?.draw && !singleMember) || adding)
              ? {
                  operation: adding,
                  run: (e) =>
                    operate(selected, direction, e.currentTarget, undefined, scope),
                }
              : undefined
          }
          remove={
            canRemove && (!duplicate?.remove || removing)
              ? {
                  operation: removing,
                  run: (e) =>
                    operate(selected, action, e.currentTarget, undefined, scope),
                }
              : undefined
          }
        >
          {!level && introduction}
          {(!level || context) && group.notes?.map((note) => <p key={note}>{note}</p>)}
          {group.selectionLevel != null && (
            <strong>Level {group.selectionLevel}</strong>
          )}
          {context &&
            (direction === "up" || group.kind === "contributes_to") &&
            first &&
            "choice" in first &&
            first.choice.kind === "access" && (
              <DecisionHeading
                context={context}
                route={first.choice.route}
                guidance={
                  direction === "up" ? context.input_label : context.input_condition
                }
              />
            )}
          {ordinaryGrants && (
            <ProgressionGrants
              grants={ordinaryGrants}
              schedules={{
                isOpen: (id) => graph.disclosures?.get(id) === true,
                setOpen: graph.setDisclosure,
              }}
            />
          )}
          {inputs.map((child, index) => (
            <div key={child.key} className="progression-graph__decision">
              {start && child.headingKey !== inputs[index - 1]?.headingKey && (
                <DecisionHeading context={child.contribution} route={child.route} />
              )}
              {renderGroup(child, true)}
            </div>
          ))}
          {group.rows.length > 0 &&
            (levels.length ? (
              levels.map((child) => renderGroup(child, true))
            ) : (
              <InspectionRows
                rows={
                  inputs.length
                    ? display.filter(
                        (row) =>
                          !(
                            "choice" in row &&
                            row.choice.kind === "access" &&
                            row.choice.contribution
                          ),
                      )
                    : display
                }
                group={
                  grouped ||
                  group.declaredGrants ||
                  group.grants ||
                  group.notes?.length ||
                  group.kind === "providers" ||
                  group.kind === "native_ancestry" ||
                  group.kind === "selectable"
                    ? group
                    : undefined
                }
                groupState={
                  direction === "up" && !group.declaredGrants && !context
                    ? {
                        scope: key,
                        expanded: [...(graph.disclosures ?? [])]
                          .filter(([, open]) => open)
                          .map(([id]) => id),
                        setExpanded: graph.setDisclosure,
                        partial: !complete,
                      }
                    : undefined
                }
                direction={direction}
                {...rowHandlers}
              />
            ))}
          {group.casting && (
            <ProgressionCasting
              schedule={group.casting}
              schedules={{
                isOpen: (id) => graph.disclosures?.get(id) === true,
                setOpen: graph.setDisclosure,
              }}
            />
          )}
        </ProgressionInspectorGroup>
      </section>
    );
  }
}

function highlightGroup(
  groups: Record<GraphDirection, InspectorSection[]>,
  selected: string,
  key: string,
) {
  const edges = new Set<string>(),
    nodes = new Set<string>();
  for (const direction of ["up", "down"] as const) {
    for (const section of groups[direction]) {
      const group = [
        section,
        ...levelSections(section),
        ...contributionSections(section),
      ].find((item) => JSON.stringify([selected, direction, item.key]) === key);
      if (!group) continue;
      for (const row of group.rows) {
        if (!row.connector) continue;
        edges.add(row.connector);
        if (
          "choice" in row &&
          row.choice.kind === "access" &&
          row.choice.contribution
        ) {
          const { source, target, contribution } = row.choice;
          for (const [from, to, leg] of contributionSegments(
            source,
            target,
            contribution,
          )) {
            edges.add(contributionEdgeId(from, to, leg));
            nodes.add(from);
            nodes.add(to);
          }
        }
        const node = inspectorRowNode(row, direction);
        if (node) nodes.add(node);
      }
    }
  }
  return { nodes, edges };
}

function focusInspectorSection(
  heading: HTMLElement | null,
  direction: GraphDirection,
  reveal = false,
) {
  const scroller = heading
    ?.closest("aside")
    ?.querySelector<HTMLElement>(".progression-graph__sections");
  const section = scroller?.querySelector<HTMLElement>(
    `[data-inspector-direction="${direction}"]`,
  );
  if (!scroller || !section) return false;
  const pane = progressionScrollOwner(scroller);
  const start = section.getBoundingClientRect().top;
  const title = heading?.getBoundingClientRect().top;
  const keepTitle =
    pane !== scroller && title != null && start - title < pane.clientHeight / 2;
  pane.scrollTop +=
    (keepTitle ? title - 12 : start) - progressionScrollBounds(pane).top;
  if (reveal && pane === scroller) section.scrollIntoView({ block: "nearest" });
  section.focus({ preventScroll: true });
  return true;
}

// Only request a member proof when its title is opened. A shared pool can
// use one representative read for display, never for a scoped destination.
function MemberTitlePath({
  arrival,
  owner,
  member,
  generation,
  label,
  expected,
}: {
  arrival: Arrival;
  owner: Exclude<ProgressionTarget, { kind: "record" }>;
  member: string;
  generation: string;
  label: string;
  expected: ProgressionTarget;
}) {
  const query = useQuery(choiceMembersQuery(owner, generation, [member], arrival.step));
  const entry = query.data?.entries[0];
  if (query.isPending) return <span role="status">Loading {arrival.label}…</span>;
  const candidates = entry?.actions?.filter(
    (action) =>
      action.subject.kind === expected.kind &&
      (action.subject.kind === "record"
        ? action.subject.record_key === member
        : expected.kind !== "record" && action.subject.key === expected.key),
  );
  const destination = candidates?.length === 1 ? candidates[0] : undefined;
  const target = destination
    ? linkedTarget(destination)
    : entry &&
        !entry.actions?.length &&
        expected.kind === "record" &&
        !expected.visit_scope
      ? expected
      : undefined;
  if (!target)
    return (
      <Button type="link" size="small" onClick={() => void query.refetch()}>
        Retry {arrival.label}
      </Button>
    );
  return (
    <ProgressionSubjectLink
      subject={target}
      label={label}
      mode="graph"
      openOptions={!!destination && opensOptions(destination)}
    >
      {arrival.label}
    </ProgressionSubjectLink>
  );
}

function InspectionRows({
  generation,
  ambiguous,
  currentOffer,
  rows,
  groupState,
  group,
  direction,
  subject,
  tracedMember,
  visibleNotes,
  onShow,
  onUnpin,
  inspectableNode,
  onFollow,
  onRemove,
  onDetails,
  onReference,
  operationFor,
}: {
  generation: string;
  ambiguous?: readonly Arrival[];
  currentOffer?: string;
  rows: InspectorRow[];
  group?: InspectorSection;
  groupState?: GroupState;
  direction: GraphDirection;
  subject: GraphItem;
  tracedMember?: string;
  visibleNotes: ReadonlySet<string>;
  onUnpin: (choice: GraphChoice, trigger: HTMLElement) => void;
  onShow: (
    choice: GraphChoice,
    direction: GraphDirection,
    trigger: HTMLElement,
    scope?: GraphScope,
  ) => void;
  inspectableNode: (row: InspectorRow, direction: GraphDirection) => string | undefined;
  onFollow: (id: string, trigger: HTMLElement, path?: GraphPath) => void;
  onRemove: (choice: GraphChoice, trigger: HTMLElement) => void;
  onDetails: (
    row: InspectorRow,
    direction: GraphDirection,
    trigger: HTMLElement,
  ) => void;
  onReference: (event: MouseEvent<HTMLElement>, record: RecordNavigationView) => void;
  operationFor: (choice: GraphChoice) => Operation | undefined;
}) {
  const roles = new Set<string>();
  const firstAlternate = new Map<string, string>();
  const shown = conditionRows(rows, (row) =>
    "choice" in row && row.choice.kind === "dependent"
      ? row.choice.conditionKey
      : undefined,
  ).map(({ row, first, key }) => ({
    row,
    role: (() => {
      if (!("choice" in row && row.choice.kind === "access" && row.choice.contribution))
        return;
      const context = row.choice.contribution;
      const role = memberRoleKey(context, row.choice.route);
      if (roles.has(role)) return;
      roles.add(role);
      return [context.member_label, context.restriction].filter(Boolean).join(" · ");
    })(),
    heading:
      first && key && "choice" in row && row.choice.kind === "dependent"
        ? row.choice.requirementLabel
        : undefined,
    display: inspectorRowPresentation(row, subject, direction, group),
  }));
  for (const { row, display } of shown)
    if (
      "choice" in row &&
      row.choice.kind === "access" &&
      row.choice.alternate &&
      row.choice.read &&
      !firstAlternate.has(row.choice.read.record_key)
    )
      firstAlternate.set(row.choice.read.record_key, display.id);
  const repeats = new Map<string, (readonly string[])[]>();
  if (direction === "up")
    for (const { display } of shown) {
      const group = repeats.get(display.label) ?? [];
      group.push(display.facts);
      repeats.set(display.label, group);
    }
  const captionFor = recordCaptions(
    shown.map(({ display }) => display),
    subject,
  );
  return (
    <ProgressionAccessRows
      className="progression-graph__rows"
      items={shown}
      state={groupState}
      rowKey={({ display }) => display.id}
      describe={({ row, display }) => ({
        label: display.label,
        routes:
          "choice" in row ? row.occurrences?.map((choice) => choice.route) : undefined,
        identity: display.identity,
        route:
          "choice" in row && row.choice.kind === "access"
            ? row.choice.route
            : undefined,
      })}
      renderRow={(item, onFocus, subgroup) => {
        const { row, display } = item;
        const known = "choice" in row ? undefined : row;
        const choice = "choice" in row ? row.choice : undefined;
        const { id, label, level, facts, description, navigation, hasDetails } =
          display;
        const selector =
          choice?.kind === "access" ? accessSelector(choice.route) : undefined;
        const owner =
          selector && subgroup?.dedications?.get(selector.dedication)?.[0] === item
            ? selector.dedication_title
            : undefined;
        const caption = captionFor(display, subgroup?.mixedKinds);
        const shared =
          subgroup?.level != null && choice?.kind === "access"
            ? levelGroupFacts(choice.route, display.comparison)
            : undefined;
        const comparison =
          shared || subgroup?.dedications ? undefined : display.comparison;
        const access = choice?.kind === "access" ? choice : undefined;
        const supplier = access?.supplier?.choice;
        const current = !!currentOffer && currentOffer === supplier?.step?.offer;
        const cap =
          supplier?.offer_maximum != null
            ? "Up to level " + supplier.offer_maximum
            : undefined;
        const summary = comparison
          ? []
          : choice?.kind === "access" &&
              ((direction === "up" &&
                (choice.action?.role === "provider" ||
                  choice.action?.role === "decision" ||
                  choice.action?.role === "pool")) ||
                (direction === "down" && choice.action?.role === "pool"))
            ? (shared ?? facts).filter(
                (note) =>
                  !visibleNotes.has(note) &&
                  note !== cap &&
                  note !== supplier?.step?.pool_title,
              )
            : (shared ?? facts);
        const actionTarget = caption?.disambiguates
          ? label + " (" + caption.text + ")"
          : label;
        const connection = row.connector;
        const via = "choice" in row ? row.via : undefined;
        const node = connection || via ? inspectableNode(row, direction) : undefined;
        const contribution = choice?.kind === "access" && choice.contribution;
        // A contributor can also grant the very same record independently.
        const origin =
          contribution && group?.kind === "contributes_to"
            ? contribution.provider.label
            : group?.kind === "fixed_grants" &&
                choice?.kind === "access" &&
                "mechanism" in choice.route &&
                choice.route.award?.receipt.spell
              ? group.title
              : undefined;
        const path = access?.route.path;
        const peers = repeats.get(label);
        const distinct =
          peers && peers.length > 1
            ? facts.find(
                (note) => peers.filter((other) => other.includes(note)).length === 1,
              )
            : undefined;
        const qualifier =
          supplier?.step?.pool_title || cap
            ? [supplier?.step?.pool_title && supplier.title, cap]
                .filter(Boolean)
                .join(" · ")
            : access?.alternate
              ? access.action?.title
              : direction === "up" && contribution
                ? path?.label
                : distinct;
        const actionLabel = [
          origin ? actionTarget + " via " + origin : actionTarget,
          qualifier,
        ]
          .filter(Boolean)
          .join(" · ");
        const titleTarget =
          display.target &&
          (access?.action ||
            access?.contribution ||
            access?.route.path?.answer ||
            display.target.kind !== "record" ||
            display.target.visit_scope)
            ? display.target
            : undefined;
        const member = direction === "down" && subject.step && path?.answer;
        const routes =
          ambiguous &&
          !member &&
          access?.variants?.flatMap((route) => {
            if (route.kind !== "access" || !route.action) return [];
            const proof = route.route.path?.evidence;
            const via = ambiguous.find(
              (a) => a.step.offer === (proof?.predecessor ?? proof?.step.offer),
            );
            return via ? [{ ...via, target: linkedTarget(route.action) }] : [];
          });
        const alternatives = member
          ? ambiguous
          : routes && new Set(routes.map((a) => subjectId(a.target))).size > 1
            ? routes
            : undefined;
        const operation = choice && operationFor(choice);
        const action = node
          ? "Follow"
          : operation?.status === "failed"
            ? "Retry drawing"
            : "Draw";
        return (
          <li
            key={id}
            onFocusCapture={onFocus}
            aria-current={
              direction === "down" && tracedMember && path?.answer === tracedMember
                ? "true"
                : undefined
            }
            data-inspector-row={id}
            data-contribution-route={
              choice?.kind === "access" && choice.contribution
                ? choice.route.id
                : undefined
            }
            data-choice-kind={choice?.kind}
            data-drawn={node ? "" : undefined}
          >
            {item.role && <div className="record-progression__meta">{item.role}</div>}
            {item.heading && <strong>{item.heading}</strong>}
            {access?.alternate &&
              navigation &&
              firstAlternate.get(navigation.record_key) === id && (
                <div className="progression-graph__choice-heading">
                  <strong>{label}</strong>
                  <ReadRecord navigation={navigation} label={"Read " + label} />
                </div>
              )}
            {owner && <strong className="progression-dedication">{owner}</strong>}
            <div className="progression-graph__choice-heading">
              <ProgressionRelationshipIdentity
                className="progression-graph__choice-label"
                actions={
                  titleTarget &&
                  !access?.alternate &&
                  navigation && (
                    <ReadRecord navigation={navigation} label={"Read " + label} />
                  )
                }
                title={
                  titleTarget && alternatives ? (
                    <GraphPathChooser
                      content={alternatives.map((arrival) =>
                        member && arrival.target.kind !== "record" ? (
                          <MemberTitlePath
                            key={arrival.step.offer}
                            arrival={arrival}
                            owner={arrival.target}
                            member={member}
                            generation={generation}
                            label={label}
                            expected={titleTarget}
                          />
                        ) : (
                          <ProgressionSubjectLink
                            key={arrival.step.offer}
                            subject={arrival.target}
                            mode="graph"
                            label={label}
                            openOptions={
                              direction === "down" &&
                              !!access?.action &&
                              opensOptions(access.action)
                            }
                          >
                            {arrival.label}
                          </ProgressionSubjectLink>
                        ),
                      )}
                    >
                      <Button
                        size="small"
                        type="link"
                        aria-label={qualifier ? actionLabel : undefined}
                      >
                        {access?.alternate
                          ? (access.action?.title ?? qualifier ?? label)
                          : label}
                      </Button>
                    </GraphPathChooser>
                  ) : titleTarget ? (
                    <ProgressionSubjectLink
                      subject={titleTarget}
                      openOptions={
                        direction === "down" &&
                        !!access?.action &&
                        opensOptions(access.action)
                      }
                      mode="graph"
                      label={label}
                      accessibleLabel={qualifier ? actionLabel : undefined}
                    >
                      {access?.alternate
                        ? (access.action?.title ?? qualifier ?? label)
                        : label}
                    </ProgressionSubjectLink>
                  ) : navigation ? (
                    <AtlasLink
                      {...recordDestination({
                        recordKey: navigation.record_key,
                        selection: navigation,
                      })}
                      onClick={(event) => onReference(event, navigation)}
                    >
                      {label}
                    </AtlasLink>
                  ) : (
                    label
                  )
                }
                comparison={
                  comparison && {
                    ...comparison,
                    role: selector
                      ? comparison.role + " through " + selector.dedication_title
                      : comparison.role,
                  }
                }
                level={level}
                optionCount={display.optionCount}
                facts={caption ? [caption.text, ...summary] : summary}
                metadata={
                  choice?.kind === "dependent" && choice.conditionKey
                    ? choice.alternative
                      ? "Alternative prerequisite"
                      : undefined
                    : description
                }
              >
                {access?.supplier?.via && (
                  <div className="record-progression__meta">
                    Through <SourceRecord node={access.supplier.via} />
                  </div>
                )}
                {access?.supplier?.through && (
                  <div className="record-progression__meta">
                    Through{" "}
                    <ProgressionSubjectLink
                      mode="graph"
                      label={access.supplier.through.title}
                      subject={linkedTarget(access.supplier.through)}
                    >
                      {access.supplier.through.title}
                    </ProgressionSubjectLink>
                  </div>
                )}
                {supplier &&
                  (current || cap || supplier.step?.pool_title) &&
                  !access?.comparison && (
                    <div
                      className="record-progression__meta"
                      aria-current={current || undefined}
                    >
                      {[
                        current && "Current path",
                        (cap || supplier.step?.pool_title) && qualifier,
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </div>
                  )}
                {direction === "up" &&
                  (access?.action?.role === "decision" ||
                    access?.action?.role === "pool") &&
                  access.item.optionCount != null && (
                    <div className="record-progression__meta">
                      {access.item.optionCount}{" "}
                      {access.item.optionCount === 1 ? "option" : "options"}
                    </div>
                  )}
                {access?.comparison && (
                  <div className="record-progression__meta">
                    {access.comparison.label}
                    {cap && " · " + cap}
                    {access.comparison.optionCount != null
                      ? " · " + access.comparison.optionCount + " options"
                      : ""}
                  </div>
                )}
                {choice?.distinction && (
                  <div className="record-progression__meta">{choice.distinction}</div>
                )}
                {choice?.kind === "access" && choice.route.kind !== "build_link" && (
                  <SpellPoolLink route={choice.route} />
                )}
              </ProgressionRelationshipIdentity>
              {(node || (choice && !connection)) && (
                <InlineIconButton
                  className="progression-graph__choice-navigation"
                  label={
                    !node && access?.comparison
                      ? action +
                        " " +
                        actionLabel +
                        " and " +
                        access.comparison.label +
                        (access.comparison.optionCount != null
                          ? " (" + access.comparison.optionCount + " options)"
                          : "")
                      : `${action} ${actionLabel} in graph`
                  }
                  title={`${action} in graph`}
                  icon={
                    node ? (
                      <LocateFixed aria-hidden="true" />
                    ) : (
                      <Plus aria-hidden="true" />
                    )
                  }
                  loading={
                    operation?.status === "pending"
                      ? { delay: loadingFeedbackDelay }
                      : false
                  }
                  onClick={(event) => {
                    if (node) onFollow(node, event.currentTarget, path);
                    else if (choice)
                      onShow(
                        choice,
                        direction,
                        event.currentTarget,
                        "choice" in row && row.occurrences
                          ? { key: id, choices: row.occurrences }
                          : undefined,
                      );
                  }}
                />
              )}
              {access &&
                connection &&
                (access.supplier ||
                  (direction === "down" &&
                    (access.alternate ||
                      access.action?.role === "pool" ||
                      access.action?.role === "decision" ||
                      path?.label))) && (
                  <InlineIconButton
                    label={"Remove " + actionLabel + " from graph"}
                    title="Remove this connection"
                    icon={<Minus aria-hidden="true" />}
                    onClick={(event) => onRemove(access, event.currentTarget)}
                  />
                )}
              {((connection && !node) || hasDetails) && (
                <InlineIconButton
                  className="progression-graph__choice-info"
                  label={`Details for ${actionLabel}`}
                  title="Connection details"
                  icon={<Info aria-hidden="true" />}
                  onClick={(event) => onDetails(row, direction, event.currentTarget)}
                />
              )}
            </div>
            {via && choice && (
              <div className="progression-graph__indirect">
                <span>Via {via}</span>
                <Button
                  type="link"
                  size="small"
                  data-inspector-action="direct"
                  aria-label={`${connection ? "Remove" : "Draw"} direct line for ${actionLabel}`}
                  loading={
                    operation?.status === "pending"
                      ? { delay: loadingFeedbackDelay }
                      : false
                  }
                  onClick={(event) =>
                    connection
                      ? onUnpin(choice, event.currentTarget)
                      : onShow(choice, direction, event.currentTarget)
                  }
                >
                  {connection ? "Remove direct line" : "Draw direct line"}
                </Button>
              </div>
            )}
            {direction === "down" && choice?.kind === "access" && (
              <OptionConditions
                choices={("choice" in row && row.occurrences) || [choice]}
                onReference={onReference}
              />
            )}
            {known && known.inputs.length > 0 && (
              <InspectionRows
                generation={generation}
                ambiguous={ambiguous}
                visibleNotes={visibleNotes}
                rows={known.inputs}
                direction={direction}
                subject={subject}
                onShow={onShow}
                onUnpin={onUnpin}
                inspectableNode={inspectableNode}
                onFollow={onFollow}
                onRemove={onRemove}
                onDetails={onDetails}
                onReference={onReference}
                operationFor={operationFor}
              />
            )}
            {choice?.kind === "prerequisite" &&
              requirementChildren(choice.clause).length > 0 && (
                <AccessRequirements
                  requirements={requirementChildren(choice.clause)}
                  onReference={onReference}
                />
              )}
            {operation?.status === "failed" && (
              <GraphActionError error={operation.error} />
            )}
          </li>
        );
      }}
    />
  );
}

function OptionConditions({
  choices,
  onReference,
}: {
  choices: readonly Extract<GraphChoice, { kind: "access" }>[];
  onReference: (event: MouseEvent<HTMLElement>, record: RecordNavigationView) => void;
}) {
  // Use the conditions for this specific route. Option requirements alone
  // can include a prerequisite which the current provider already fulfills.
  return choices.map(({ route, id }) => {
    if (!("mechanism" in route)) return null;
    const facts = qualificationDetails(route, "outgoing");
    if (!facts?.additional.length) return null;
    return (
      <div className="progression-graph__condition" key={id}>
        {choices.length > 1 && <span>{route.label} · </span>}
        <span>Also requires</span> ·{" "}
        {requirementPhrase(facts.additional, ({ label, navigation, link_suffix }) =>
          navigation ? (
            <>
              <AtlasLink
                {...recordDestination({
                  recordKey: navigation.record_key,
                  selection: navigation,
                })}
                onClick={(event) => onReference(event, navigation)}
              >
                {label}
              </AtlasLink>
              {link_suffix}
            </>
          ) : (
            label + (link_suffix ?? "")
          ),
        )}
      </div>
    );
  });
}

function LegendItem({ kind }: { kind: ConnectionTreatment }) {
  const { label, dash } = connectionStyles[kind];
  return (
    <span>
      <svg width="23" height="8" aria-hidden="true">
        <line
          x1="0"
          y1="4"
          x2="23"
          y2="4"
          stroke="currentColor"
          strokeWidth={edgeStyle.strokeWidth}
          strokeDasharray={dash}
        />
      </svg>
      {label}
    </span>
  );
}

function GraphActionError({
  error,
  onReload,
  reloadLabel,
}: {
  error: Error;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  if (error instanceof GraphClearanceError)
    return (
      <div className="progression-graph__meta" role="status">
        Previous graph kept. This update couldn’t be drawn clearly.
      </div>
    );
  return (
    <ProgressionError error={error} onReload={onReload} reloadLabel={reloadLabel} />
  );
}

function DirectionSection({
  title,
  controlLabel,
  hasRows,
  sectionKey,
  grouped,
  expandAll,
  bulkOperation,
  direction,
  branch,
  inspection,
  count,
  retry,
  collapsible,
  operation,
  operate,
  onReload,
  reloadLabel,
  children,
}: {
  title: string;
  controlLabel?: string;
  hasRows: boolean;
  sectionKey?: string;
  grouped: boolean;
  expandAll: boolean;
  bulkOperation?: Operation;
  direction: GraphDirection;
  branch?: BranchStatus;
  inspection?: BranchInspection;
  count?: number;
  retry: () => void;
  collapsible: boolean;
  operation?: Operation;
  operate: (action: GraphAction, trigger: HTMLElement) => void;
  onReload?: () => void;
  reloadLabel?: string;
  children: ReactNode;
}) {
  const status = bulkOperation?.status ?? branch?.status;
  const directionLabel =
    controlLabel ?? (direction === "up" ? "prerequisites" : downstreamConnections);
  const fold = direction === "up" ? "collapse-up" : "collapse-down";
  const error =
    bulkOperation?.status === "failed"
      ? bulkOperation.error
      : branch?.status === "failed"
        ? branch.error
        : operation?.status === "failed"
          ? operation.error
          : undefined;
  const canExpand =
    expandAll || status === "ready" || status === "pending" || status === "failed";
  const hasContent =
    hasRows || canExpand || collapsible || operation || inspection?.error;
  if (!hasContent && !inspection?.pending && status !== "checking") return null;
  return (
    <section
      className="progression-graph__requirements"
      aria-label={title}
      data-inspector-direction={direction}
      data-group-section={sectionKey}
      tabIndex={-1}
    >
      {!grouped && hasContent && (
        <div className="progression-graph__section-heading">
          <h5>
            {title}
            {!inspection?.pending &&
              !inspection?.error &&
              count != null &&
              count > 0 && <span className="progression-graph__meta"> ({count})</span>}
          </h5>
          <div className="progression-graph__section-actions">
            {canExpand && (
              <Button
                type="text"
                size="small"
                data-expand={direction}
                aria-label={
                  status === "failed"
                    ? `Retry ${directionLabel}`
                    : `Draw ${directionLabel} on graph`
                }
                loading={status === "pending" ? { delay: loadingFeedbackDelay } : false}
                onClick={(event) => operate(direction, event.currentTarget)}
              >
                {status === "failed"
                  ? "Retry"
                  : controlLabel === "members"
                    ? "Draw members"
                    : expandAll
                      ? "Draw all"
                      : "Draw on graph"}
              </Button>
            )}
            {(collapsible || operation) && (
              <Button
                type="text"
                size="small"
                data-collapse={direction}
                aria-label={`Remove ${directionLabel} from graph`}
                loading={
                  operation?.status === "pending"
                    ? { delay: loadingFeedbackDelay }
                    : false
                }
                onClick={(event) => operate(fold, event.currentTarget)}
              >
                Remove from graph
              </Button>
            )}
          </div>
        </div>
      )}
      {inspection?.pending && (
        <LoadingStatus
          className="progression-graph__meta"
          label={`Checking ${directionLabel}…`}
        />
      )}
      {error && (
        <GraphActionError error={error} onReload={onReload} reloadLabel={reloadLabel} />
      )}
      {children}
      {inspection?.error && (
        <div className="progression-graph__retry">
          <GraphActionError
            error={inspection.error}
            onReload={onReload}
            reloadLabel={reloadLabel}
          />
          <Button type="link" size="small" onClick={retry}>
            Retry {directionLabel}
          </Button>
        </div>
      )}
    </section>
  );
}
