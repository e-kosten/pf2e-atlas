import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Empty, Segmented, type TooltipProps } from "antd";
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ChevronRight,
  GitFork,
  Info,
  LocateFixed,
  Maximize2,
  PanelBottom,
  RotateCw,
} from "lucide-react";
import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type MouseEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import type {
  ProgressionRequirementView,
  RecordDetailView,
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
  shownDependents,
  graphItemId,
  type GraphBranchPage,
  type GraphChoice,
  type GraphContents,
  type GraphDirection,
} from "./progressionGraphModel";
import {
  ProgressionGraphCanvas,
  ignorePointerFocusForTooltip,
  restoreGraphCardFocus,
  type ProgressionCanvasActions,
} from "./ProgressionGraphCanvas";
import {
  GraphClearanceError,
  canRestoreGraph,
  useProgressionGraph,
  type BranchStatus,
  type InspectedChoice,
  type GraphAction,
  type Operation,
} from "./progressionGraphSession";
import {
  inspectorGroups,
  inspectorRowKey,
  type InspectorRow,
} from "./progressionGraphInspection";
import { useInspectorBookmark } from "./progressionInspectorBookmark";
import type { ExpansionFraming, GraphViewport } from "./progressionGraphCamera";
import type { GraphOrientation } from "./progressionGraphOrientation";
import {
  edgeStyle,
  type GraphLayout,
  type ProgressionEdge,
} from "./progressionGraphLayout";
import {
  accessLabel,
  connectionStyles,
  connectionTreatment,
  downstreamConnections,
  type ConnectionTreatment,
} from "./progressionGraphPresentation";
import { ProgressionError } from "./ProgressionError";
import {
  progressionNeedsReload,
  progressionQuery,
  type ProgressionOverview,
} from "./recordExploreQueries";
import "./progressionGraph.css";

const graphTooltipMedia = "(hover: hover)";

function subscribeToGraphTooltipMedia(notify: () => void) {
  const media = window.matchMedia(graphTooltipMedia);
  media.addEventListener("change", notify);
  return () => media.removeEventListener("change", notify);
}

function canHoverGraphControls() {
  return window.matchMedia(graphTooltipMedia).matches;
}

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

type Props = {
  detail: RecordDetailView;
  visit: string;
  surface: RefObject<HTMLDivElement | null>;
  getScroller: () => Element | null;
  onReference?: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
  onList: () => void;
  onPrepared?: () => void;
};

export default function ProgressionGraph(props: Props) {
  const { detail, onReload, reloadLabel, onList, onPrepared } = props;
  const client = useQueryClient();
  const restoring = canRestoreGraph(client, props.visit, detail);
  const inheritedReference = useReferenceRecordNavigation();
  const onReference = props.onReference ?? inheritedReference;
  const overview = useQuery(
    progressionQuery(detail.selected.record_key, detail.artifact_generation, {
      kind: "overview",
    }),
  );
  const graphAvailable = overview.data && overview.data.result.has_graph_paths === true;
  const incoming = useQuery({
    ...progressionQuery(detail.selected.record_key, detail.artifact_generation, {
      kind: "paths",
      direction: "incoming",
      offset: 0,
    }),
    enabled: !!graphAvailable,
    retryOnMount: false,
  });
  const error =
    overview.error ?? (progressionNeedsReload(incoming.error) ? incoming.error : null);
  const settledWithoutLayout = !!error || graphAvailable === false;
  const incomingSettled = incoming.isFetched;
  useLayoutEffect(() => {
    if (settledWithoutLayout) onPrepared?.();
  }, [onPrepared, settledWithoutLayout]);
  if (onPrepared && (settledWithoutLayout || (!restoring && !incomingSettled)))
    return null;
  if (error && (!restoring || progressionNeedsReload(error))) {
    return (
      <ProgressionError
        error={error}
        retry={() => void (overview.error ? overview.refetch() : incoming.refetch())}
        onReload={onReload}
        reloadLabel={reloadLabel}
      />
    );
  }
  if (!overview.data && !restoring)
    return <LoadingStatus label="Loading progression…" />;
  if (overview.data && graphAvailable === false) {
    const { ancestry_feat_pools, access_pools, available_through } =
      overview.data.result;
    const ancestry =
      ancestry_feat_pools.length || available_through.ancestry_routes.entries.length;
    const featAccess =
      access_pools.length || available_through.access_providers.entries.length;
    return (
      <Empty
        image={Empty.PRESENTED_IMAGE_SIMPLE}
        description={
          ancestry
            ? "Ancestry feat access is available in List."
            : featAccess
              ? "Feat access is available in List."
              : "No linked prerequisites or dependent records."
        }
      >
        {Boolean(ancestry || featAccess) && <Button onClick={onList}>Show list</Button>}
      </Empty>
    );
  }
  if (!restoring && !incomingSettled)
    return <LoadingStatus label="Loading progression paths…" />;
  const graph = (
    <GraphWorkspace
      {...props}
      onReference={onReference}
      overview={overview.data}
      incoming={incoming.data?.result}
      incomingSettled={incomingSettled}
      inspectionError={!overview.data ? error : null}
      retryInspectionData={() => void overview.refetch()}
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

function GraphWorkspace({
  detail,
  visit,
  surface,
  getScroller,
  onReference: readerReference,
  onReload,
  reloadLabel,
  onList,
  onPrepared,
  overview,
  incoming,
  incomingSettled,
  inspectionError,
  retryInspectionData,
}: Props & {
  overview?: ProgressionOverview;
  incoming: Extract<GraphBranchPage, { kind: "paths" }> | undefined;
  incomingSettled: boolean;
  inspectionError: Error | null;
  retryInspectionData: () => void;
}) {
  // A touch tap or restored focus can leave a tooltip over neighboring controls.
  const showTooltips = useSyncExternalStore(
    subscribeToGraphTooltipMedia,
    canHoverGraphControls,
  );
  const inheritedReference = useReferenceRecordNavigation();
  const onReference = readerReference ?? inheritedReference;
  const graph = useProgressionGraph(
    detail,
    overview,
    incoming,
    incomingSettled,
    visit,
    surface,
  );
  const { frame, selected, connector, layoutRequest } = graph;
  const prepared = !!(frame || graph.initialError || graph.staleError);
  useLayoutEffect(() => {
    if (prepared) onPrepared?.();
  }, [onPrepared, prepared]);
  const layoutPending = layoutRequest?.status === "pending";
  const arrangingLayout = useDelayedLoading(layoutPending, layoutRequest);
  const [placement, setPlacement] = useState<{
    fullscreen: boolean;
    center?: GraphViewport;
    inlineHeight?: number;
  }>(() => ({ fullscreen: graph.bookmark?.fullscreen ?? false }));
  const fullscreenActive = useRef(placement.fullscreen);
  const {
    scroller: inspectorScroller,
    rememberFocus: rememberInspectorFocus,
    rememberLink: rememberInspectorLink,
    onScroll: rememberInspectorScroll,
    acceptInput: acceptInspectorInput,
  } = useInspectorBookmark(
    graph.bookmark,
    graph.rememberBookmark,
    Boolean(frame && !onPrepared && !graph.staleError),
    !inspectionError &&
      (!overview || [...graph.inspection.values()].some(({ pending }) => pending)),
    placement.fullscreen,
  );
  const cameraIntent = useRef(0);
  const pendingExpansion = useRef<(ExpansionFraming & { version: symbol }) | undefined>(
    undefined,
  );
  const [expansionOverflow, setExpansionOverflow] = useState(false);
  const [located, setLocated] = useState<string>();
  const inspectorButton = useRef<HTMLButtonElement>(null);
  const layoutControl = useRef<HTMLDivElement>(null);
  const relayoutButton = useRef<HTMLButtonElement>(null);
  const readerReturn = useRef<{ scroller: Element; top: number } | undefined>(
    undefined,
  );
  const activeBody = useRef<HTMLDivElement>(null);
  const canvasActions = useRef<ProgressionCanvasActions>(null);
  const fullscreenButton = useRef<HTMLButtonElement>(null);
  const inspectorHeading = useRef<HTMLHeadingElement>(null);
  const focusInspector = useRef(false);
  const inspectDirection = useRef<GraphDirection>(undefined);
  const focusBeforeChange = useRef<{
    element: HTMLElement;
    card?: string;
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
      focusInspectorSection(heading, inspectDirection.current)
    )
      inspectDirection.current = undefined;
  }, [selected, connector?.id, graph.inspection]);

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
    if (card) restoreGraphCardFocus(card);
    else (action ?? inspectorHeading.current)?.focus({ preventScroll: true });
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

  function showInspector(direction?: GraphDirection) {
    const heading = inspectorHeading.current;
    if (!heading) return;
    if (direction) inspectDirection.current = direction;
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
    const scroller = getScroller();
    if (!scroller) return;
    registerCameraIntent();
    if (readerReturn.current?.scroller !== scroller)
      readerReturn.current = { scroller, top: scroller.scrollTop };
    const top =
      scroller === document.scrollingElement
        ? 0
        : scroller.getBoundingClientRect().top + scroller.clientTop;
    scroller.scrollTop += heading.getBoundingClientRect().top - top - 12;
    heading.focus({ preventScroll: true });
  }

  function returnToGraph() {
    const trigger = inspectorButton.current;
    if (!trigger) return;
    registerCameraIntent();
    const previous = readerReturn.current;
    readerReturn.current = undefined;
    if (previous?.scroller === getScroller())
      previous.scroller.scrollTop = previous.top;
    trigger.scrollIntoView({ block: "nearest" });
    trigger.focus({ preventScroll: true });
  }

  function select(id: string, fromInspector = false) {
    setLocated(undefined);
    if (fromInspector || selected !== id || connector) registerCameraIntent();
    if (fromInspector) canvasActions.current?.revealCard(id);
    if (selected === id && !connector) return;
    focusInspector.current = fromInspector;
    graph.select(id);
  }

  function selectConnector(id?: string, fromInspector = false) {
    setLocated(undefined);
    if (!id && !connector) return;
    registerCameraIntent();
    if (id) canvasActions.current?.frameConnector(id);
    if (id === connector?.id) return;
    focusInspector.current = fromInspector;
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
  ) {
    setLocated(undefined);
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
          card: card?.dataset.graphNode,
          direction: fold === "up" || fold === "down" ? fold : undefined,
        };
      },
      choice,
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
    graph.rememberBookmark({ fullscreen });
    setPlacement({
      fullscreen,
      center,
      inlineHeight: fullscreen ? body?.getBoundingClientRect().height : undefined,
    });
  }

  function showReference(event: MouseEvent<HTMLElement>, record: RecordNavigationView) {
    if (!onReference || !isPrimaryActivation(event)) return;
    event.preventDefault();
    registerCameraIntent();
    const trigger = event.currentTarget;
    const linkKey = rememberInspectorLink(trigger);
    onReference(record.record_key, trigger, record, undefined, {
      kind: "progression-graph",
      linkKey,
      rememberHandoff: () => rememberInspectorLink(trigger),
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
  const item = contents.items.get(selected) ?? contents.items.get(frame.graph.anchor)!;
  const navigation = item.navigation;
  const hiding = graph.operation("hide");
  const selectedTreatment = connector && connectionTreatment(connector);
  const upstream = graph.inspection.get("up");
  const downstream = graph.inspection.get("down");
  const connectorAccess = new Map(connector?.access?.map((route) => [route.id, route]));
  let optionRequirements = connector?.optionRequirements;
  for (const {
    route,
    optionRequirements: requirements,
  } of graph.connectorOffers.values()) {
    connectorAccess.set(route.id, route);
    if (!optionRequirements?.length) optionRequirements = requirements;
  }
  const targetLevel = connector && contents.items.get(connector.target)?.level;
  const offerLevelOnTarget =
    selectedTreatment === "prerequisite" &&
    targetLevel != null &&
    [...connectorAccess.values()].some(
      ({ kind, level }) => kind === "offer" && level === targetLevel,
    );
  const groups = {
    up: inspectorGroups(selected, "up", contents, layout.edges, upstream?.rows ?? []),
    down: inspectorGroups(
      selected,
      "down",
      contents,
      layout.edges,
      downstream?.rows ?? [],
    ),
  };

  const accessConnectors = new Set<string>();
  for (const row of [...groups.up, ...groups.down].flatMap(({ rows }) => rows)) {
    if ("choice" in row && row.choice.kind === "access" && row.connector)
      accessConnectors.add(row.connector);
  }

  function locate(id: string) {
    registerCameraIntent();
    setLocated(id);
    canvasActions.current?.frameConnector(id);
    if (inspectorButton.current?.getClientRects().length) returnToGraph();
  }

  function inspectBranch(id: string, direction: GraphDirection) {
    select(id);
    showInspector(direction);
    if (
      id === selected &&
      !connector &&
      focusInspectorSection(inspectorHeading.current, direction)
    )
      inspectDirection.current = undefined;
  }

  const rowHandlers = {
    subjectLabel: item.label,
    accessConnectors,
    onView: (choice: GraphChoice, edge: ProgressionEdge) => {
      if (choice.kind === "access") {
        selectConnector(edge.id, true);
        return;
      }
      const other =
        choice.kind === "prerequisite" ? edge.source : graphItemId(choice.item);
      if (other) select(other, true);
    },
    onShow: (choice: GraphChoice, direction: GraphDirection, trigger: HTMLElement) =>
      operate(selected, direction, trigger, choice),
    onLocate: locate,
    onInspect: (id: string) => selectConnector(id, true),
    onSelectCard: (id: string) => select(id, true),
    onReference: showReference,
    operationFor: graph.choiceOperation,
  };

  const canvas = (
    <ProgressionGraphCanvas
      layout={layout}
      orientation={frame.orientation}
      frameVersion={frame.version}
      layoutRevision={frame.layoutRevision}
      consumeExpansion={consumeExpansion}
      showTooltips={showTooltips}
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
            <PaneIconButton
              ref={relayoutButton}
              label="Re-layout"
              icon={<RotateCw size={16} aria-hidden="true" />}
              tooltip={showTooltips}
              onFocusCapture={ignorePointerFocusForTooltip}
              aria-disabled={layoutPending}
              onClick={() => {
                if (!layoutPending) requestLayout();
              }}
            />
            <PaneIconButton
              ref={inspectorButton}
              className="progression-graph__inspector-jump"
              label={connector ? "Selected connection" : "Selected entry"}
              icon={<PanelBottom size={16} aria-hidden="true" />}
              tooltip={showTooltips}
              onFocusCapture={ignorePointerFocusForTooltip}
              onClick={() => showInspector()}
            />
            {!placement.fullscreen && (
              <PaneIconButton
                ref={fullscreenButton}
                label="Open fullscreen graph"
                icon={<Maximize2 size={16} />}
                tooltip={showTooltips}
                onFocusCapture={ignorePointerFocusForTooltip}
                onClick={() => transfer(true)}
              />
            )}
          </div>
        </>
      }
      ref={canvasActions}
      selected={selected}
      connector={connector}
      locatedConnector={layout.edges.find(({ id }) => id === located)}
      getCamera={graph.getCamera}
      initialCenter={placement.center}
      branches={graph.branches}
      onVisible={(ids) => {
        if (fullscreenActive.current === placement.fullscreen) graph.setVisible(ids);
      }}
      onExpand={(id, direction, trigger, inspect) =>
        inspect ? inspectBranch(id, direction) : operate(id, direction, trigger)
      }
      onSelect={select}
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
      aria-label={connector ? "Selected graph connection" : "Selected graph entry"}
      onFocusCapture={(event) => rememberInspectorFocus(event.target)}
      onPointerDownCapture={acceptInspectorInput}
      onWheelCapture={acceptInspectorInput}
    >
      <div className="progression-graph__identity">
        {connector && (
          <Button
            className="progression-graph__inspector-return"
            type="text"
            size="small"
            icon={<ArrowLeft aria-hidden="true" />}
            onClick={() => selectConnector(undefined, true)}
          >
            Back to {item.label}
          </Button>
        )}
        <h4 ref={inspectorHeading} tabIndex={-1} aria-label={connector?.ariaLabel}>
          {connector && selectedTreatment ? (
            selectedTreatment === "multiple" ? (
              `${endpointLabel(contents, connector.source, connector.target)} → ${endpointLabel(contents, connector.target, connector.source)}`
            ) : (
              connectionStyles[selectedTreatment].label
            )
          ) : navigation ? (
            <AtlasLink
              {...recordDestination({
                recordKey: navigation.record_key,
                selection: navigation,
              })}
              onClick={(event) => showReference(event, navigation)}
            >
              {item.linkLabel ?? item.label}
            </AtlasLink>
          ) : (
            item.label
          )}
          {!connector &&
            navigation &&
            item.linkLabel &&
            item.label.slice(item.linkLabel.length)}
        </h4>
        {!connector && item.level != null && (
          <div className="progression-graph__meta">Level {item.level}</div>
        )}
        <Button
          type="text"
          className="progression-graph__inspector-jump"
          onClick={returnToGraph}
        >
          Back to graph
        </Button>
        {!connector && groups.up.length > 0 && groups.down.length > 0 && (
          <div
            className="progression-graph__inspector-nav"
            role="group"
            aria-label="Connection directions"
          >
            <Button
              type="link"
              size="small"
              onClick={() => focusInspectorSection(inspectorHeading.current, "up")}
            >
              Incoming
            </Button>
            <Button
              type="link"
              size="small"
              onClick={() => focusInspectorSection(inspectorHeading.current, "down")}
            >
              Outgoing
            </Button>
          </div>
        )}
      </div>
      {connector ? (
        <>
          <div
            className="progression-graph__sections"
            ref={inspectorScroller}
            onScroll={rememberInspectorScroll}
          >
            <div className="progression-graph__requirements">
              <ul className="progression-graph__rows">
                {(
                  [
                    [
                      connector.source,
                      connector.target,
                      connector.reference ? "Record" : "From",
                    ],
                    [
                      connector.target,
                      connector.source,
                      connector.reference ? "Referenced in" : "To",
                    ],
                  ] as const
                ).map(([id, other, end]) => (
                  <li key={id}>
                    <div className="progression-graph__endpoint-role">
                      {end}
                      {offerLevelOnTarget &&
                        id === connector.target &&
                        ` · Level ${targetLevel}`}
                    </div>
                    <RelationshipRow
                      label={endpointLabel(contents, id, other)}
                      icon={<LocateFixed aria-hidden="true" size={14} />}
                      onSelect={() => focusEndpoint(id)}
                    />
                  </li>
                ))}
              </ul>
            </div>
            {connectorAccess.size > 0 && (
              <section className="progression-graph__requirements">
                <ul className="progression-graph__rows">
                  {!connector.accessOnly &&
                    !connector.reference &&
                    selectedTreatment !== "prerequisite" && (
                      <li>
                        <strong>
                          {connector.alternative
                            ? "Alternative prerequisite"
                            : "Prerequisite"}
                        </strong>
                      </li>
                    )}
                  {[...connectorAccess.values()].map((route) => {
                    const sharedOffer =
                      selectedTreatment === "prerequisite" && route.kind === "offer";
                    const label =
                      sharedOffer &&
                      (route.level == null || route.level === targetLevel)
                        ? route.label
                        : accessLabel(route);
                    return (
                      <li key={route.id}>
                        <strong>{label}</strong>
                        {route.label !== label && (
                          <div className="progression-graph__meta">{route.label}</div>
                        )}
                        {route.feat_level != null &&
                          (!sharedOffer ||
                            !offerLevelOnTarget ||
                            route.feat_level !== targetLevel) && (
                            <div className="progression-graph__meta">
                              Printed level {route.feat_level}
                            </div>
                          )}
                        {route.selector_level != null && (
                          <div className="progression-graph__meta">
                            Selector level {route.selector_level}
                          </div>
                        )}
                        {route.notes?.map((note, index) => (
                          <div className="progression-graph__meta" key={index}>
                            {note}
                          </div>
                        ))}
                        {route.evidence && (
                          <AtlasLink
                            {...recordDestination({
                              recordKey: route.evidence.record_key,
                              selection: route.evidence,
                            })}
                            onClick={(event) => showReference(event, route.evidence!)}
                          >
                            Source
                          </AtlasLink>
                        )}
                      </li>
                    );
                  })}
                </ul>
                {!!optionRequirements?.length && (
                  <details>
                    <summary>
                      Prerequisites for {contents.items.get(connector.target)?.label}
                    </summary>
                    <AccessRequirements
                      requirements={optionRequirements}
                      onReference={showReference}
                    />
                  </details>
                )}
              </section>
            )}
          </div>
        </>
      ) : (
        <>
          <div
            className="progression-graph__sections"
            ref={inspectorScroller}
            onScroll={rememberInspectorScroll}
          >
            {inspectionError && (
              <section
                className="progression-graph__requirements"
                aria-label="Connection details"
              >
                <ProgressionError error={inspectionError} retry={retryInspectionData} />
              </section>
            )}
            {(["up", "down"] as const).map((direction) => {
              const inspection = inspectionError
                ? undefined
                : direction === "up"
                  ? upstream
                  : downstream;
              const sections = groups[direction];
              const conjunction = layout.edges.find(({ id }) =>
                sections.some(
                  ({ conjunctionConnector }) => conjunctionConnector === id,
                ),
              );
              const count = sections.reduce(
                (total, { rows }) => total + rows.length,
                0,
              );
              const action = direction === "up" ? "collapse-up" : "collapse-down";
              const providersOnly =
                direction === "up" &&
                sections.length === 1 &&
                sections[0].title === "Available through";
              const title =
                sections.length === 1
                  ? sections[0].title
                  : direction === "up"
                    ? sections.length > 1
                      ? "Incoming connections"
                      : "Prerequisites"
                    : "Downstream connections";
              return (
                <DirectionSection
                  key={direction}
                  title={title}
                  direction={direction}
                  controlLabel={providersOnly ? "access providers" : undefined}
                  headingActions={
                    conjunction && (
                      <InspectConnection
                        edge={conjunction}
                        contents={contents}
                        onInspect={rowHandlers.onInspect}
                      />
                    )
                  }
                  branch={statuses?.get(direction)}
                  inspection={inspection}
                  count={count}
                  retry={() => graph.retryInspection(direction)}
                  collapsible={graph.pruning.has(action)}
                  operation={graph.operation(action)}
                  operate={(action, trigger) => operate(selected, action, trigger)}
                  onReload={onReload}
                  reloadLabel={reloadLabel}
                >
                  {sections.map((section) => {
                    return (
                      <BranchRows
                        key={section.title}
                        title={sections.length > 1 ? section.title : undefined}
                      >
                        <InspectionRows
                          rows={section.rows}
                          direction={direction}
                          layout={layout}
                          contents={contents}
                          {...rowHandlers}
                        />
                      </BranchRows>
                    );
                  })}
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
        </>
      )}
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
    <section className="progression-graph" aria-label="Progression graph">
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

function BranchRows({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <section
      className={title ? "progression-graph__branch-rows" : undefined}
      aria-label={title}
    >
      {title && <h6>{title}</h6>}
      {children}
    </section>
  );
}

function focusInspectorSection(heading: HTMLElement | null, direction: GraphDirection) {
  const scroller = heading
    ?.closest("aside")
    ?.querySelector<HTMLElement>(".progression-graph__sections");
  const section = scroller?.querySelector<HTMLElement>(
    `[data-inspector-direction="${direction}"]`,
  );
  if (!scroller || !section) return false;
  scroller.scrollTop +=
    section.getBoundingClientRect().top - scroller.getBoundingClientRect().top;
  section.focus({ preventScroll: true });
  return true;
}

function InspectionRows({
  rows,
  direction,
  subjectLabel,
  layout,
  contents,
  onView,
  onShow,
  onLocate,
  onInspect,
  onSelectCard,
  accessConnectors,
  onReference,
  operationFor,
}: {
  rows: InspectorRow[];
  direction: GraphDirection;
  subjectLabel: string;
  layout: GraphLayout;
  contents: GraphContents;
  onView: (choice: GraphChoice, edge: ProgressionEdge) => void;
  onShow: (
    choice: GraphChoice,
    direction: GraphDirection,
    trigger: HTMLElement,
  ) => void;
  onLocate: (id: string) => void;
  onInspect: (id: string) => void;
  onSelectCard: (id: string) => void;
  accessConnectors: ReadonlySet<string>;
  onReference: (event: MouseEvent<HTMLElement>, record: RecordNavigationView) => void;
  operationFor: (choice: GraphChoice) => Operation | undefined;
}) {
  return (
    <ul className="progression-graph__rows">
      {rows.map((row) => {
        const known = "choice" in row ? undefined : row;
        const choice = "choice" in row ? row.choice : undefined;
        const item = "choice" in row ? row.choice.item : row.item;
        const id = inspectorRowKey(row);
        const label = choice?.label ?? item.label;
        const connection = row.connector;
        const edge = layout.edges.find(({ id }) => id === connection);
        const operation = choice && operationFor(choice);
        const description =
          choice?.kind === "access" && choice.route.kind !== "reference"
            ? accessLabel(choice.route)
            : choice?.kind === "dependent" && choice.requirementLabel !== subjectLabel
              ? choice.requirementLabel
              : known?.alternative
                ? "Alternative"
                : undefined;
        const navigation =
          choice?.kind === "prerequisite" ? choice.clause.navigation : item.navigation;
        const action = connection
          ? "Locate"
          : operation?.status === "failed"
            ? "Retry showing"
            : "Show";
        const localCard =
          known && !isJoin(item) && layout.nodes.some(({ id }) => id === known.node);
        const adjacentAction =
          edge && choice && !edge.reference
            ? () => onView(choice, edge)
            : known && localCard && (!navigation || known.selectCard)
              ? () => onSelectCard(known.node)
              : undefined;
        const adjacentLabel =
          choice?.kind === "access" && edge ? connectionLabel(edge, contents) : label;
        const adjacentTitle =
          choice?.kind === "access" ? "Inspect connection" : "Select card";
        return (
          <li key={id} data-inspector-row={id} data-choice-kind={choice?.kind}>
            <div className="progression-graph__choice-heading">
              {(choice || connection) && (
                <InlineIconButton
                  key="graph-action"
                  className="progression-graph__choice-action"
                  label={`${action} ${label} in graph`}
                  title={`${action} in graph`}
                  icon={
                    connection ? (
                      <LocateFixed aria-hidden="true" />
                    ) : (
                      <GitFork aria-hidden="true" />
                    )
                  }
                  loading={
                    operation?.status === "pending"
                      ? { delay: loadingFeedbackDelay }
                      : false
                  }
                  onClick={(event) => {
                    if (connection) onLocate(connection);
                    else if (choice) onShow(choice, direction, event.currentTarget);
                  }}
                />
              )}
              {!navigation && adjacentAction ? (
                <RelationshipRow
                  key="name"
                  label={label}
                  description={description}
                  ariaLabel={adjacentLabel}
                  onSelect={adjacentAction}
                />
              ) : (
                <div key="name" className="progression-graph__choice-label">
                  {navigation ? (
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
                  )}
                  {description && (
                    <span className="progression-graph__route-description">
                      {description}
                    </span>
                  )}
                </div>
              )}
              {navigation && adjacentAction && (
                <InlineIconButton
                  key="adjacent"
                  className="progression-graph__choice-view"
                  label={adjacentLabel}
                  title={adjacentTitle}
                  aria-description={adjacentTitle}
                  icon={<ChevronRight size={14} aria-hidden="true" />}
                  onClick={adjacentAction}
                  tooltip={false}
                />
              )}
              {edge &&
                (edge.reference ||
                  (choice?.kind !== "access" && !accessConnectors.has(edge.id))) && (
                  <InspectConnection
                    key="inspect"
                    edge={edge}
                    contents={contents}
                    onInspect={onInspect}
                  />
                )}
            </div>
            {known && known.inputs.length > 0 && (
              <InspectionRows
                rows={known.inputs}
                direction={direction}
                subjectLabel={subjectLabel}
                layout={layout}
                contents={contents}
                onView={onView}
                onShow={onShow}
                onLocate={onLocate}
                onInspect={onInspect}
                onSelectCard={onSelectCard}
                accessConnectors={accessConnectors}
                onReference={onReference}
                operationFor={operationFor}
              />
            )}
            {choice?.kind === "prerequisite" && choice.clause.children.length > 0 && (
              <AccessRequirements
                requirements={choice.clause.children}
                onReference={onReference}
              />
            )}
            {choice?.kind === "access" &&
              choice.route.notes?.map((note, index) => (
                <div
                  key={index}
                  className="progression-graph__choice-label progression-graph__meta"
                >
                  {note}
                </div>
              ))}
            {operation?.status === "failed" && (
              <GraphActionError error={operation.error} />
            )}
          </li>
        );
      })}
    </ul>
  );
}

function InspectConnection({
  edge,
  contents,
  onInspect,
}: {
  edge: ProgressionEdge;
  contents: GraphContents;
  onInspect: (id: string) => void;
}) {
  return (
    <InlineIconButton
      className="progression-graph__choice-inspect"
      label={`Inspect connection: ${connectionLabel(edge, contents)}`}
      title="Inspect connection"
      icon={<Info size={14} aria-hidden="true" />}
      onClick={() => onInspect(edge.id)}
    />
  );
}

function AccessRequirements({
  requirements,
  onReference,
}: {
  requirements: readonly ProgressionRequirementView[];
  onReference: (event: MouseEvent<HTMLElement>, record: RecordNavigationView) => void;
}) {
  return (
    <ul className="progression-graph__rows">
      {requirements.map(({ path, navigation, label, link_suffix, children }) => (
        <li key={path}>
          {navigation ? (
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
          )}
          {link_suffix}
          {!!children.length && (
            <AccessRequirements requirements={children} onReference={onReference} />
          )}
        </li>
      ))}
    </ul>
  );
}

function groupOwner(contents: GraphContents, id: string) {
  const item = contents.items.get(id);
  if (!item || !isJoin(item)) return;
  const owner = shownDependents(contents, id)[0];
  return contents.items.get(owner)?.label;
}

function endpointLabel(contents: GraphContents, id: string, other: string) {
  const label = contents.items.get(id)!.label;
  const owner = groupOwner(contents, id);
  return owner && owner !== contents.items.get(other)?.label
    ? `${label} (${owner})`
    : label;
}

function connectionLabel(edge: ProgressionEdge, contents: GraphContents) {
  const owner = groupOwner(contents, edge.source) ?? groupOwner(contents, edge.target);
  return owner ? `${edge.ariaLabel} (${owner})` : edge.ariaLabel;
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
  headingActions,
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
  headingActions?: ReactNode;
  direction: GraphDirection;
  branch?: BranchStatus;
  inspection?: { rows: InspectedChoice[]; pending: boolean; error?: Error };
  count?: number;
  retry: () => void;
  collapsible: boolean;
  operation?: Operation;
  operate: (action: GraphAction, trigger: HTMLElement) => void;
  onReload?: () => void;
  reloadLabel?: string;
  children: ReactNode;
}) {
  const status = branch?.status;
  const directionLabel =
    controlLabel ?? (direction === "up" ? "prerequisites" : downstreamConnections);
  const fold = direction === "up" ? "collapse-up" : "collapse-down";
  const error =
    branch?.status === "failed"
      ? branch.error
      : operation?.status === "failed"
        ? operation.error
        : undefined;
  const canExpand = status === "ready" || status === "pending" || status === "failed";
  if (
    !count &&
    !inspection?.pending &&
    !inspection?.error &&
    !canExpand &&
    !collapsible &&
    !operation &&
    status !== "checking"
  )
    return null;
  return (
    <section
      className="progression-graph__requirements"
      aria-label={title}
      data-inspector-direction={direction}
      tabIndex={-1}
    >
      <div className="progression-graph__section-heading">
        <h5>
          {title}
          {!inspection?.pending && !inspection?.error && count != null && count > 0 && (
            <span className="progression-graph__meta"> ({count})</span>
          )}
        </h5>
        {headingActions && (
          <div className="progression-graph__section-inspect">{headingActions}</div>
        )}
        <div className="progression-graph__section-actions">
          {canExpand && (
            <Button
              type="text"
              size="small"
              data-expand={direction}
              aria-label={
                status === "failed"
                  ? `Retry ${directionLabel}`
                  : `Expand ${directionLabel}`
              }
              loading={status === "pending" ? { delay: loadingFeedbackDelay } : false}
              onClick={(event) => operate(direction, event.currentTarget)}
            >
              {status === "failed" ? "Retry" : "Expand"}
            </Button>
          )}
          {(collapsible || operation) && (
            <Button
              type="text"
              size="small"
              data-collapse={direction}
              aria-label={`Collapse ${directionLabel}`}
              loading={
                operation?.status === "pending"
                  ? { delay: loadingFeedbackDelay }
                  : false
              }
              onClick={(event) => operate(fold, event.currentTarget)}
            >
              Collapse
            </Button>
          )}
        </div>
      </div>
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

function RelationshipRow({
  label,
  description,
  ariaLabel,
  icon = <ChevronRight aria-hidden="true" size={14} />,
  onSelect,
}: {
  label: string;
  description?: string;
  ariaLabel?: string;
  icon?: ReactNode;
  onSelect: () => void;
}) {
  return (
    <Button
      type="text"
      size="small"
      className="progression-graph__relationship"
      aria-label={ariaLabel}
      onClick={onSelect}
    >
      <span>
        {label}
        {description && (
          <span className="progression-graph__route-description">{description}</span>
        )}
      </span>
      {icon}
    </Button>
  );
}
