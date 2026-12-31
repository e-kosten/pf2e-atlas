export { prepareProgressionGraph } from "./progressionGraphSession";
import { SpellBrowse } from "./SpellProgression";
import { GraphSpellFacts } from "./GraphSpellFacts";
import type { ProgressionGraphRoot } from "./progressionBranchScan";
import type { ListTarget } from "./ProgressionListLayout";
import type { GraphJump, JumpBookmark } from "./progressionGraphTransition";
import { centerOf } from "./progressionGraphNavigation";
import { isJoin } from "./progressionGraphModel";
import { GraphSteps } from "./GraphSteps";
import { useGraphViews } from "./useGraphViews";
import { useProgressionGraphInspector } from "./useProgressionGraphInspector";
import { ProgressionPoolLevel } from "./ProgressionLevelPicker";
import { ProgressionControls } from "./progressionContext";
import { supportingPaths } from "./progressionGraphPaths";
import { SourceRecord } from "./ChoiceProgression";
import { Qualifications, ListLinks } from "./ProgressionListLinks";
import type { ProgressionTarget } from "../../app/progressionLocation";
import {
  progressionScrollBounds,
  progressionScroller,
  trackProgressionReading,
} from "./progressionScroller";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import { Button, Empty, Segmented } from "antd";

import {
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent,
  type RefObject,
} from "react";
import { useRouter } from "@tanstack/react-router";
import { BookOpen } from "lucide-react";
import { PaneIconLink } from "../ui/actions/PaneAction";
import { recordDestination } from "../../app/destinations";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import type {
  ProgressionGraphPageView,
  RecordNavigationView,
} from "../../generated/atlas";
import { LoadingStatus, useDelayedLoading } from "../ui/LoadingStatus";
import { AtlasModal } from "../ui/overlays/AtlasModal";
import type { RecordReferenceHandler } from "./PreparedContent";
import { ReferenceHelpProvider, useReferenceRecordNavigation } from "./ReferenceHelp";
import { ReferenceHelpHost } from "./ReferenceHelpHost";
import {
  graphNodeId,
  isComparison,
  graphSubject,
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
  useProgressionGraph,
  type GraphBookmark,
  type GraphVisitSnapshot,
} from "./progressionGraphSession";
import { SpellListBrowse } from "./ProgressionOutcomes";
import { inspectorRowKey } from "./progressionGraphInspection";
import {
  useInspectorBookmark,
  type InspectorPosition,
} from "./progressionInspectorBookmark";
import { ProgressionConnectionDetails } from "./ProgressionConnectionDetails";
import type { GraphViewport } from "./progressionGraphCamera";
import type { GraphOrientation } from "./progressionGraphOrientation";
import { displayedCard, displayedTreatment } from "./progressionGraphDisplay";
import {
  connectionStyles,
  type ConnectionTreatment,
} from "./progressionGraphPresentation";
import { ProgressionError } from "./ProgressionError";
import {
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
  GraphActionError,
  GraphSources,
  SourceFacts,
  GraphRequirements,
  ChoiceLinks,
  ConnectionActions,
  ConnectionChooser,
  expressionFor,
} from "./ProgressionGraphInspector";
import { ProgressionRecordFacts } from "./ProgressionRecordFacts";
import {
  useGraphRemovalMode,
  GraphRemovalPanel,
  GraphRemovalConfirmation,
  GraphRemovalProvider,
} from "./ProgressionGraphRemoval";
import { useGraphCanvasCommands } from "./useGraphCanvasCommands";
import { CardMenu, QuickAdd } from "./ProgressionGraphEdits";
import { GraphEdits } from "./progressionGraphEditContext";
import { useQuickPicker } from "./useQuickPicker";
import "./progressionGraph.css";
import "./progressionGraphReader.css";
import {
  layoutOptions,
  GraphPathButton,
  LegendItem,
  GraphToolbar,
} from "./ProgressionGraphControls";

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
  const router = useRouter();
  const readerSelection = activation?.readerSelection;
  const inheritedReference = useReferenceRecordNavigation();
  const onReference = readerReference ?? inheritedReference;
  const activeBody = useRef<HTMLDivElement>(null);
  const graph = useProgressionGraph(
    root,
    visit,
    surface,
    !!onPrepared,
    initialPage,
    activeBody,
  );
  const { frame, selected, connector, relationship, layoutRequest } = graph;
  const views = useGraphViews(visit, frame?.reflowRevision ?? frame?.version);
  const [hidden, setHidden] = useState(false);
  const picker = useQuickPicker(graph);
  const generation =
    root.kind === "record" ? root.detail.artifact_generation : root.generation;
  const { selectionKey, upstream, downstream, retryInspection, inspectorFor } =
    useProgressionGraphInspector(graph);
  const relationshipKey =
    relationship?.kind === "connector"
      ? JSON.stringify([relationship.id, relationship.uses])
      : relationship?.id;
  const jumping = useDelayedLoading(!!graph.jumpStatus?.pending);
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
    ready && !relationship && !hidden,
    inspecting,
    placement.fullscreen,
    selected,
    pendingTarget,
    onReaderJump,
  );
  useLayoutEffect(() => {
    if (!ready || hidden || relationshipKey || !entryScroller.current) return;
    return trackProgressionReading(entryScroller.current, "inspector").disconnect;
  }, [ready, selected, hidden, relationshipKey, placement.fullscreen, entryScroller]);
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
    ready && Boolean(relationship) && !hidden,
    graph.relationshipPending,
    placement.fullscreen,
    relationshipKey,
  );
  const inspectorButton = useRef<HTMLButtonElement>(null);
  const backToGraphButton = useRef<HTMLButtonElement>(null);
  const layoutControl = useRef<HTMLDivElement>(null);
  const relayoutButton = useRef<HTMLButtonElement>(null);
  const readerReturn = useRef<{ scroller: Element; top: number } | undefined>(
    undefined,
  );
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

  const {
    registerCameraIntent,
    consumeExpansion,
    notice,
    expansionOverflow,
    setExpansionOverflow,
    operate,
    confirmation,
    cancelRemoval,
    retryIncomingConnections,
  } = useGraphCanvasCommands({
    graph,
    onPickerAdd: picker.added,
    activeBody,
    inspectorHeading,
    fullscreenActive,
    fullscreen: placement.fullscreen,
    pendingTarget,
  });
  const removal = useGraphRemovalMode({ graph, operate, picker, cancelRemoval });
  useLayoutEffect(() => {
    if (removal.active || confirmation) graph.cancelJump();
    const owner = activation?.pending?.trigger;
    if (owner?.dataset.progressionPathTrigger === "pivot" && !owner.isConnected)
      activation?.cancel();
  });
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
    if (!target.explicit || (!frame.canvas.items.has(subject) && !graph.preview)) {
      pendingTarget.current = undefined;
      return;
    }
    if (
      frame.branch &&
      frame.canvas.items.has(subject) &&
      !frame.branch.shown.items.has(subject)
    ) {
      if (!graph.jumpStatus) navigate({ id: subject });
      return;
    }
    if (selected !== subject || relationship) {
      graph.select(subject);
      canvasActions.current?.focusCard(subject);
      return;
    }
    const { groups } = inspectorFor(frame);
    const focus = target.focus;
    const section = [...groups.down, ...groups.up].find(
      (group) => group.key === target.section,
    );
    const rows = section?.rows.filter((row) => {
      if (!("choice" in row) || isComparison(row.choice)) return false;
      const c = row.choice;
      return (
        !focus ||
        (c.kind === "access" &&
          c.contribution?.decision_id === focus.decision &&
          c.contribution.group_id === focus.group &&
          (!focus.member || focus.member === c.route.id))
      );
    });
    if (!rows?.length && inspecting && !graph.ambiguous) return;
    pendingTarget.current = undefined;
    const drawn = rows?.find((row) => row.connector);
    const missing = rows?.some(
      (row) => "choice" in row && !row.connector && !row.represented && !row.via,
    );
    if (missing && !graph.ambiguous && !inspectionError && !target.keepCardFocus) {
      canvasActions.current?.focusCard(subject);
      picker.show(subject, target);
      return;
    }
    if (target.keepCardFocus) return;
    revealEntry();
    if (drawn?.connector && !graph.ambiguous) {
      enterConnection.current = "keyboard";
      rememberConnectionOrigin(undefined, drawn.connector);
      if (focus && "choice" in drawn)
        graph.selectRelationship(
          groups.down.includes(section!) ? "down" : "up",
          inspectorRowKey(drawn),
        );
      else graph.selectConnector(drawn.connector);
    } else {
      acceptEntryInput();
      focusInspector.current = true;
    }
  });
  useLayoutEffect(() => {
    const heading = inspectorHeading.current;
    if (heading && focusInspector.current) {
      focusInspector.current = false;
      if (inspectorButton.current?.getClientRects().length) showInspector();
      else heading.focus({ preventScroll: true });
    }
  });

  function revealEntry() {
    setHidden(false);
  }

  function inspectorOuterScroller() {
    return placement.fullscreen
      ? activeBody.current?.closest(".ant-modal-body")
      : getScroller();
  }

  function showInspector() {
    setHidden(false);
    const heading = !relationship
      ? inspectorHeading.current
      : connectionHeading.current;
    if (!heading) return;
    const stacked = Boolean(inspectorButton.current?.getClientRects().length);
    if (stacked && !relationship) inspectorOrigin.current = inspectorButton.current;
    const scroller = inspectorOuterScroller();
    if (
      relationship &&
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

  function navigate(command: GraphJump, from?: JumpBookmark["center"]) {
    const viewport = activeBody.current?.querySelector<HTMLElement>(
      ".progression-graph__viewport",
    );
    const camera = graph.getCamera();
    if (!frame || !viewport || !camera || removal.active || confirmation) return;
    registerCameraIntent();
    const center =
      from ??
      centerOf(camera.viewport, {
        width: viewport.clientWidth,
        height: viewport.clientHeight,
      });
    graph.jump(command, center, (old, revision, boundary) => {
      if (command.previous) views.pop();
      else views.rememberJump(old, boundary);
      const exiting = command.toggle && !command.anchor;
      const restore =
        command.previous?.center ?? (exiting ? old.fullCenter : undefined);
      views.motion.current = {
        revision,
        center: restore,
        relative:
          command.previous?.anchor && command.previous.anchorPoint
            ? { id: command.previous.anchor, ...command.previous.anchorPoint }
            : undefined,
        id: command.id,
        focus: !restore || !!command.previous,
        fit: command.toggle && !!command.anchor,
      };
      if (!command.locate) views.setActiveCard(command.id);
    });
  }
  function select(id: string, fromCard = false) {
    const item = frame?.canvas.items.get(id);
    if (
      fromCard &&
      frame?.branch &&
      item &&
      !isJoin(item) &&
      frame.branch.anchor !== id
    ) {
      navigate({ id, anchor: id });
      return;
    }
    if (selected === id && !relationship) {
      graph.cancelJump();
      return;
    }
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
    setHidden(false);
    if (id === connector?.id && !frame?.branch) return;
    registerCameraIntent();
    rememberConnectionOrigin(undefined, origin === "keyboard" ? id : undefined);
    enterConnection.current = origin === "keyboard" ? "keyboard" : undefined;
    graph.selectConnector(id, true);
  }

  function focusEndpoint(id: string) {
    registerCameraIntent();
    canvasActions.current?.focusCard(id);
    const viewport = activeBody.current?.querySelector(".progression-graph__viewport");
    viewport?.scrollIntoView({ block: "nearest" });
    const drawId = frame && displayedCard(frame.layout, id)?.id;
    const card = viewport?.querySelector<HTMLButtonElement>(
      `[data-graph-node="${CSS.escape(drawId ?? id)}"]`,
    );
    if (card) restoreGraphCardFocus(card);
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
    readReference(record.record_key, event.currentTarget, record, landing);
  }

  const readReference: RecordReferenceHandler = (
    key,
    trigger,
    record,
    landing,
    origin,
  ) => {
    if (!onReference) return;
    if (!trigger) return onReference(key, trigger, record, landing, origin);
    registerCameraIntent();
    const rememberLink = trigger.closest(
      '[data-progression-inspector-layer="connection"]',
    )
      ? rememberDetailLink
      : rememberEntryLink;
    const linkKey = rememberLink(trigger);
    onReference(key, trigger, record, landing, {
      kind: "progression-graph",
      linkKey,
      rememberHandoff: () => rememberLink(trigger),
    });
  };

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
  const layoutFeedback = graph.jumpStatus?.retry ? (
    <>
      Couldn’t show branch.{" "}
      <Button type="link" onClick={graph.jumpStatus.retry}>
        Retry
      </Button>
    </>
  ) : jumping ? (
    "Arranging branch…"
  ) : arrangingLayout ? (
    layoutProgress
  ) : layoutRequest?.status === "failed" ? (
    <>
      Layout failed.{" "}
      <Button type="link" aria-label="Retry layout" onClick={retryLayout}>
        Retry
      </Button>
    </>
  ) : notice ? (
    notice
  ) : frame?.branch && frame.branch.anchor !== selected ? (
    <Button
      type="link"
      size="small"
      disabled={removal.active || !!confirmation}
      onClick={() => {
        if (frame.branch)
          navigate({ id: frame.branch.anchor, anchor: frame.branch.anchor });
      }}
    >
      Return to {frame.canvas.items.get(frame.branch.anchor)?.label}
    </Button>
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

  const { layout } = frame;
  const {
    item,
    paths,
    through,
    countsDiffer,
    activeProvider,
    optionRules,
    qualifications,
    optionSource,
    groups,
  } = inspectorFor(frame);
  const rank = activeProvider?.choice.step?.spell?.graph;
  const navigation = item.navigation;
  const alreadyReading =
    readerSelection && navigation && sameSelection(navigation, readerSelection);
  const activeTarget = graph.activeTarget;
  const pivot = !connector && selected !== graph.rootId && activeTarget;
  const pathButtons = paths.size > 0 && (
    <div
      className="progression-graph__paths"
      role="group"
      aria-label={connector ? "Connection paths" : "Drawn paths"}
    >
      {[...paths].map(([key, path]) => (
        <GraphPathButton
          key={key}
          selected={selectionKey === key}
          onClick={() => {
            graph.inspectPath(path);
            focusInspector.current = true;
          }}
        >
          {path.label}
        </GraphPathButton>
      ))}
    </div>
  );

  const pathSource = !optionSource && through ? through : undefined;
  const controls = activeTarget && !graph.ambiguous && (
    <ProgressionControls
      key="path-controls"
      graph
      source={pathSource}
      target={activeTarget}
      generation={generation}
    />
  );
  const highlight =
    removal.effects ??
    confirmation?.effects ??
    (!relationship
      ? supportingPaths(frame.branch?.shown ?? frame.canvas, selected)
      : undefined);
  const { explanation } = graph;
  const branchActions = (
    [
      ["collapse-up", "Collapse incoming branches"],
      ["collapse-down", "Collapse outgoing branches"],
      ["hide", "Hide other branches"],
    ] as const
  ).flatMap(([action, label]) => {
    const edit = graph.pruning.get(action);
    return edit
      ? [
          {
            key: action,
            label,
            onClick: (trigger: HTMLElement) => operate(edit, trigger),
          },
        ]
      : [];
  });
  const originalRule =
    connector?.witnesses?.length && expressionFor(frame, connector.target, connector);
  const selectedUses =
    relationship?.kind === "choice" ? relationship.row.connector : undefined;
  const inspectedEdge =
    connector ?? (selectedUses ? frame.canvas.relations.get(selectedUses) : undefined);

  const canvas = (
    <ProgressionGraphCanvas
      views={views}
      dedicated={!!workspace || placement.fullscreen}
      layout={layout}
      orientation={frame.orientation}
      frameVersion={frame.version}
      layoutRevision={frame.layoutRevision}
      consumeExpansion={consumeExpansion}
      layoutControl={layoutChoice}
      toolbar={
        <GraphToolbar
          layoutFeedback={layoutFeedback}
          inspectorButton={inspectorButton}
          hidden={hidden}
          setHidden={setHidden}
          showInspector={showInspector}
          undo={
            graph.undo
              ? () => {
                  registerCameraIntent();
                  const result = graph.undo?.();
                  const viewport = activeBody.current?.querySelector<HTMLElement>(
                    ".progression-graph__viewport",
                  );
                  if (result?.camera && viewport)
                    views.motion.current = {
                      revision: result.revision,
                      center: centerOf(result.camera.viewport, {
                        width: viewport.clientWidth,
                        height: viewport.clientHeight,
                      }),
                    };
                }
              : undefined
          }
          relayoutButton={relayoutButton}
          layoutPending={layoutPending}
          requestLayout={requestLayout}
          fullscreen={placement.fullscreen}
          fullscreenButton={fullscreenButton}
          openFullscreen={() => transfer(true)}
        />
      }
      ref={canvasActions}
      selected={selected}
      connector={graph.paintedConnector}
      selectedRelation={connector?.id}
      follow={follow}
      highlight={highlight}
      getCamera={graph.getCamera}
      initialCenter={placement.center}
      onVisible={(ids) => {
        if (fullscreenActive.current === placement.fullscreen) graph.setVisible(ids);
      }}
      onSelect={(id) => select(id, true)}
      onSelectConnector={selectConnector}
      onCameraInput={() => {
        graph.cancelJump();
        views.motion.current = undefined;
        registerCameraIntent();
      }}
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
      <div className="progression-graph__identity" hidden={!!explanation}>
        <div className="progression-graph__title">
          <h4 ref={inspectorHeading} tabIndex={-1}>
            {item.label}
          </h4>
          {inspecting && (
            <LoadingStatus
              className="progression-graph__checking"
              label="Checking connections…"
              showLabel={false}
            />
          )}
          {!explanation && graph.preview && (
            <QuickAdd id={selected} label={item.label} />
          )}
          <ConnectionChooser
            key={selected}
            follow={follow}
            openConnection={(id, trigger) => {
              rememberConnectionOrigin(trigger);
              enterConnection.current = "entry";
              graph.selectConnector(id);
            }}
          />
          {!connector && navigation && !alreadyReading && (
            <PaneIconLink
              label="Read record"
              icon={<BookOpen size={16} aria-hidden />}
              href={destinationHref(
                recordDestination({
                  recordKey: navigation.record_key,
                  selection: navigation,
                }),
                router,
              )}
              onClick={(event) => showReference(event, navigation)}
            />
          )}
          <CardMenu
            key={JSON.stringify([
              selected,
              pivot,
              graph.activeBinding?.offer,
              graph.activeBinding?.path,
              graph.ambiguous?.map((a) => a.step.offer),
            ])}
            pivot={pivot || undefined}
            onPivot={(button) =>
              graph.rememberBookmark({ entry: snapshotEntry(button) })
            }
            id={selected}
            extra={branchActions}
          />
        </div>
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
        {!relationship && !graph.preview && <GraphSteps />}
        <div className="progression-graph__identity-actions">
          {!explanation &&
            (activeProvider?.choice.step?.spell ? (
              <SpellBrowse link={activeProvider.choice} generation={generation} />
            ) : (
              <SpellListBrowse action={item.spellSearch} />
            ))}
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
          {pivot && graph.preview && (
            <ProgressionSubjectLink subject={pivot} mode="graph" label={item.label}>
              Explore from here
            </ProgressionSubjectLink>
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
                    retry={() => retryIncomingConnections(retryIncoming)}
                  />
                </section>
              )}
            {pathSource && !controls && (
              <div className="progression-graph__meta progression-graph__requirements">
                {pathSource}
              </div>
            )}
            {(graph.ambiguous || countsDiffer) && (
              <div
                className="progression-graph__paths"
                role="group"
                aria-label="Drawn paths"
              >
                {(graph.ambiguous ?? item.arrivals)?.map((a) => (
                  <GraphPathButton
                    key={a.step.offer}
                    selected={a === graph.arrival}
                    onClick={() => graph.chooseArrival(a)}
                  >
                    {a.label}
                    {countsDiffer && a.count != null
                      ? " · " + a.count + (a.count === 1 ? " option" : " options")
                      : ""}
                  </GraphPathButton>
                ))}
              </div>
            )}
            {pathButtons}
            {controls}
            {activeTarget && !graph.ambiguous && graph.context?.levels?.length ? (
              <div
                className="progression-graph__requirements"
                data-inspector-row="level"
              >
                <ProgressionPoolLevel target={activeTarget} context={graph.context} />
              </div>
            ) : null}
            {optionSource ||
            rank ||
            qualifications.size > 0 ||
            optionRules?.length ||
            downstream?.related?.length ? (
              <div
                className="progression-graph__requirements"
                data-inspector-row="terms"
              >
                {optionSource && (
                  <div>
                    Through <SourceRecord node={optionSource.provider} />
                    {optionSource.via && (
                      <>
                        {" "}
                        via <SourceRecord node={optionSource.via} />
                      </>
                    )}
                  </div>
                )}
                {rank && !graph.ambiguous && (
                  <>
                    <div className="progression-graph__meta">{rank.timing}</div>
                    <Qualifications notes={rank.details} />
                  </>
                )}
                <Qualifications notes={[...qualifications]} />
                {!graph.ambiguous && (
                  <>
                    {!rank && <Qualifications notes={optionRules} />}
                    <ListLinks links={downstream?.related} />
                  </>
                )}
              </div>
            ) : null}
            <GraphSpellFacts
              key={selected}
              pages={downstream?.outcomePages}
              incoming={groups.up}
              item={item}
              complete={!!downstream && !downstream.pending && !downstream.error}
              onReference={readReference}
            />
            <GraphRequirements id={selected} onReference={showReference} />
            {item.kind === "record" && navigation && (
              <ProgressionRecordFacts
                generation={generation}
                active={!explanation}
                navigation={navigation}
                source={item.identity?.source}
                requirements={
                  graph.prerequisites ?? frame.graph.requirements.get(selected)
                }
                onReference={readReference}
                onReload={onReload}
                reloadLabel={reloadLabel}
              />
            )}
            <SourceFacts sections={groups.down} />
            <GraphSources item={item} />
            {(["up", "down"] as const).map((direction) => {
              const inspection = direction === "up" ? upstream : downstream;
              if (!inspection?.error) return null;
              return (
                <ProgressionError
                  key={direction}
                  error={inspection.error}
                  title={
                    direction === "up"
                      ? "Unable to load sources"
                      : "Unable to load options"
                  }
                  retry={() => retryInspection(direction)}
                  onReload={onReload}
                  reloadLabel={reloadLabel}
                />
              );
            })}
          </div>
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
            outsideBranch={(id) => !!frame.branch && !frame.branch.shown.items.has(id)}
            onSelectEndpoint={(id) =>
              frame.branch && !frame.branch.shown.items.has(id)
                ? navigate({ id, locate: true })
                : focusEndpoint(id)
            }
            rule={
              originalRule && connector ? (
                <GraphRequirements
                  id={connector.target}
                  edge={connector}
                  onReference={showReference}
                />
              ) : undefined
            }
            actions={
              inspectedEdge ? (
                <ConnectionActions
                  edge={inspectedEdge}
                  follow={follow}
                  readTarget={!!explanation.prerequisiteSource}
                />
              ) : (
                <ChoiceLinks item={item} />
              )
            }
            onReference={showReference}
          />
        )}
      </div>
    </aside>
  );
  const treatments = new Set(layout.edges.map(displayedTreatment));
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

  const confirmPanel = confirmation ? (
    <GraphRemovalConfirmation confirmation={confirmation} cancel={cancelRemoval} />
  ) : graph.lastFailure ? (
    <GraphActionError error={graph.lastFailure.error} />
  ) : null;
  return (
    <GraphRemovalProvider value={removal}>
      <ReferenceHelpProvider onReference={onReference ? readReference : undefined}>
        <GraphEdits.Provider
          value={{
            graph,
            picker,
            operate,
            readChoice: onReference,
            focusEndpoint,
            navigate,
            navigationBlocked: removal.active || !!confirmation,
            inspect: (id) => {
              setHidden(false);
              select(id);
              focusInspector.current = true;
            },
          }}
        >
          <section
            className={
              workspace
                ? "progression-graph progression-graph--workspace"
                : "progression-graph"
            }
            aria-label="Progression graph"
          >
            {!placement.fullscreen && (
              <>
                <GraphRemovalPanel />
                {confirmPanel}
              </>
            )}
            <div
              data-inspector-hidden={hidden || undefined}
              className="progression-graph__body"
              ref={placement.fullscreen ? undefined : activeBody}
              style={{ minHeight: placement.inlineHeight }}
            >
              <div className="progression-graph__canvas">
                {!placement.fullscreen && canvas}
              </div>
              {!placement.fullscreen && !hidden && details}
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
              afterClose={() =>
                fullscreenButton.current?.focus({ preventScroll: true })
              }
            >
              {placement.fullscreen && (
                <div className="progression-graph progression-graph--fullscreen">
                  {/* Keep the canvas in the flexible row as controls appear. */}
                  <div>
                    {legend}
                    <GraphRemovalPanel />
                    {confirmPanel}
                  </div>
                  <div
                    className="progression-graph__body"
                    data-inspector-hidden={hidden || undefined}
                    ref={activeBody}
                  >
                    <div className="progression-graph__canvas">{canvas}</div>
                    {!hidden && details}
                  </div>
                </div>
              )}
            </AtlasModal>
            {!placement.fullscreen && hasLegend && legend}
          </section>
        </GraphEdits.Provider>
      </ReferenceHelpProvider>
    </GraphRemovalProvider>
  );
}
