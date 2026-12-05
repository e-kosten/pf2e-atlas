import { RecordBrowseLink } from "./RecordBrowseLink";
import { useQuery } from "@tanstack/react-query";
import { Button, Empty, Segmented, type TooltipProps } from "antd";
import {
  ArrowDown,
  ArrowRight,
  ChevronRight,
  GitFork,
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
  useProgressionGraph,
  type BranchStatus,
  type InspectedChoice,
  type GraphAction,
  type Operation,
} from "./progressionGraphSession";
import type { ExpansionFraming, GraphViewport } from "./progressionGraphCamera";
import type { GraphOrientation } from "./progressionGraphOrientation";
import { edgeStyle, type ProgressionEdge } from "./progressionGraphLayout";
import {
  accessLabel,
  connectionRoles,
  connectionStyles,
  connectionTreatment,
  downstreamConnections,
  type ConnectionTreatment,
  graphLevelLabel,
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
  if (onPrepared && (settledWithoutLayout || !incomingSettled)) return null;
  if (error) {
    return (
      <ProgressionError
        error={error}
        retry={() => void (overview.error ? overview.refetch() : incoming.refetch())}
        onReload={onReload}
        reloadLabel={reloadLabel}
      />
    );
  }
  if (!overview.data) return <LoadingStatus label="Loading progression…" />;
  if (!graphAvailable) {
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
  if (!incomingSettled) return <LoadingStatus label="Loading progression paths…" />;
  const graph = (
    <GraphWorkspace
      {...props}
      onReference={onReference}
      overview={overview.data}
      incoming={incoming.data?.result}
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
}: Props & {
  overview: ProgressionOverview;
  incoming: Extract<GraphBranchPage, { kind: "paths" }> | undefined;
}) {
  // A touch tap or restored focus can leave a tooltip over neighboring controls.
  const showTooltips = useSyncExternalStore(
    subscribeToGraphTooltipMedia,
    canHoverGraphControls,
  );
  const inheritedReference = useReferenceRecordNavigation();
  const onReference = readerReference ?? inheritedReference;
  const graph = useProgressionGraph(detail, overview, incoming, visit, surface);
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
  }>({ fullscreen: false });
  const fullscreenActive = useRef(false);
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
    onReference(record.record_key, event.currentTarget, record);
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
  const connections = connector
    ? []
    : layout.edges.filter(
        ({ source, target }) => source === selected || target === selected,
      );
  const item = contents.items.get(selected) ?? contents.items.get(frame.graph.anchor)!;
  const level = graphLevelLabel(item);
  const navigation = item.navigation;
  const hiding = graph.operation("hide");
  const ordinaryConnections = connections.filter((edge) => !edge.accessOnly);
  const selectedTreatment = connector && connectionTreatment(connector);
  const upstream = graph.inspection.get("up");
  const downstream = graph.inspection.get("down");
  const prerequisites =
    upstream?.rows.filter(({ choice }) => choice.kind === "prerequisite") ?? [];
  const providers =
    upstream?.rows.filter(({ choice }) => choice.kind === "access") ?? [];
  const dependents =
    downstream?.rows.filter(({ choice }) => choice.kind === "dependent") ?? [];
  const offerings =
    downstream?.rows.filter(({ choice }) => choice.kind === "access") ?? [];
  const accessOnlyUp = providers.length > 0 && prerequisites.length === 0;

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
    >
      <div className="progression-graph__identity">
        <h4 ref={inspectorHeading} tabIndex={-1} aria-label={connector?.ariaLabel}>
          {selectedTreatment ? (
            connectionStyles[selectedTreatment].label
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
        {!connector && level && <div className="progression-graph__meta">{level}</div>}
        {connector && selectedTreatment === "multiple" && (
          <div className="progression-graph__meta">
            {connectionRoles(connector)
              .map((role) => connectionStyles[role].label)
              .join(", ")}
          </div>
        )}
        <Button
          type="text"
          className="progression-graph__inspector-jump"
          onClick={returnToGraph}
        >
          Back to graph
        </Button>
        {!connector && Boolean(upstream?.rows.length && downstream?.rows.length) && (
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
          <div className="progression-graph__sections">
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
                    <div className="progression-graph__endpoint-role">{end}</div>
                    <RelationshipRow
                      label={endpointLabel(contents, id, other)}
                      icon={<LocateFixed aria-hidden="true" size={14} />}
                      onSelect={() => focusEndpoint(id)}
                    />
                  </li>
                ))}
              </ul>
            </div>
            {connector.access && (
              <section className="progression-graph__requirements">
                <ul className="progression-graph__rows">
                  {connector.access.map((route) => (
                    <li key={route.id}>
                      <strong>{accessLabel(route)}</strong>
                      {route.label !== accessLabel(route) && (
                        <div className="progression-graph__meta">{route.label}</div>
                      )}
                      {route.feat_level != null && (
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
                      {route.browse?.map((browse) => (
                        <RecordBrowseLink
                          key={browse.label}
                          predicate={browse.predicate}
                        >
                          {browse.label}
                        </RecordBrowseLink>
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
                  ))}
                </ul>
                {!!connector.optionRequirements?.length && (
                  <details>
                    <summary>
                      Prerequisites for {contents.items.get(connector.target)?.label}
                    </summary>
                    <AccessRequirements
                      requirements={connector.optionRequirements}
                      onReference={showReference}
                    />
                  </details>
                )}
              </section>
            )}
          </div>
          <div className="progression-graph__actions">
            <Button
              type="text"
              size="small"
              onClick={() => selectConnector(undefined, true)}
            >
              Clear selection
            </Button>
          </div>
        </>
      ) : (
        <>
          <div className="progression-graph__sections">
            <DirectionSection
              title={
                accessOnlyUp
                  ? "Available through"
                  : item.kind === "any_of"
                    ? "Any one"
                    : item.kind === "all_of"
                      ? "All of"
                      : "Prerequisites"
              }
              direction="up"
              controlLabel={accessOnlyUp ? "access providers" : undefined}
              branch={statuses?.get("up")}
              inspection={upstream}
              count={accessOnlyUp ? providers.length : prerequisites.length}
              retry={() => graph.retryInspection("up")}
              collapsible={graph.pruning.has("collapse-up")}
              operation={graph.operation("collapse-up")}
              operate={(action, trigger) => operate(selected, action, trigger)}
              onReload={onReload}
              reloadLabel={reloadLabel}
            >
              {prerequisites.length > 0 && (
                <InspectionRows
                  rows={prerequisites}
                  direction="up"
                  layout={layout}
                  contents={contents}
                  {...rowHandlers}
                />
              )}
              {isJoin(item) && (
                <GraphRequirements
                  graph={contents}
                  target={selected}
                  onSelect={(id) => select(id, true)}
                />
              )}
              {providers.length > 0 &&
                (accessOnlyUp ? (
                  <InspectionRows
                    rows={providers}
                    direction="up"
                    layout={layout}
                    contents={contents}
                    {...rowHandlers}
                  />
                ) : (
                  <BranchRows title="Available through">
                    <InspectionRows
                      rows={providers}
                      direction="up"
                      layout={layout}
                      contents={contents}
                      {...rowHandlers}
                    />
                  </BranchRows>
                ))}
            </DirectionSection>
            <DirectionSection
              title="Downstream connections"
              direction="down"
              branch={statuses?.get("down")}
              inspection={downstream}
              count={downstream?.rows.length}
              retry={() => graph.retryInspection("down")}
              collapsible={graph.pruning.has("collapse-down")}
              operation={graph.operation("collapse-down")}
              operate={(action, trigger) => operate(selected, action, trigger)}
              onReload={onReload}
              reloadLabel={reloadLabel}
            >
              {dependents.length > 0 && (
                <BranchRows title="Required by">
                  <InspectionRows
                    rows={dependents}
                    direction="down"
                    layout={layout}
                    contents={contents}
                    {...rowHandlers}
                  />
                </BranchRows>
              )}
              {offerings.length > 0 && (
                <BranchRows title="Access routes">
                  <InspectionRows
                    rows={offerings}
                    direction="down"
                    layout={layout}
                    contents={contents}
                    {...rowHandlers}
                  />
                </BranchRows>
              )}
            </DirectionSection>
            {ordinaryConnections.length > 0 && (
              <details className="progression-graph__requirements">
                <summary>Connections</summary>
                <ul className="progression-graph__rows">
                  {ordinaryConnections.map((edge) => (
                    <li key={edge.id}>
                      <RelationshipRow
                        label={connectionLabel(edge, contents)}
                        onSelect={() => selectConnector(edge.id, true)}
                      />
                    </li>
                  ))}
                </ul>
              </details>
            )}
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

function BranchRows({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="progression-graph__branch-rows" aria-label={title}>
      <h6>{title}</h6>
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
  onReference,
  operationFor,
}: {
  rows: InspectedChoice[];
  direction: GraphDirection;
  subjectLabel: string;
  layout: { edges: ProgressionEdge[] };
  contents: GraphContents;
  onView: (choice: GraphChoice, edge: ProgressionEdge) => void;
  onShow: (
    choice: GraphChoice,
    direction: GraphDirection,
    trigger: HTMLElement,
  ) => void;
  onLocate: (id: string) => void;
  onReference: (event: MouseEvent<HTMLElement>, record: RecordNavigationView) => void;
  operationFor: (choice: GraphChoice) => Operation | undefined;
}) {
  return (
    <ul className="progression-graph__rows">
      {rows.map(({ choice, connector: connection }) => {
        const operation = operationFor(choice);
        const edge = connection && layout.edges.find(({ id }) => id === connection);
        const description =
          choice.kind === "access"
            ? accessLabel(choice.route)
            : choice.kind === "dependent" && choice.requirementLabel !== subjectLabel
              ? choice.requirementLabel
              : undefined;
        const navigation =
          choice.kind === "prerequisite"
            ? choice.clause.navigation
            : choice.item.navigation;
        const action = connection
          ? "Locate"
          : operation?.status === "failed"
            ? "Retry showing"
            : "Show";
        return (
          <li
            key={choice.id}
            className="progression-graph__choice"
            data-choice-kind={choice.kind}
          >
            <div className="progression-graph__choice-heading">
              <InlineIconButton
                className="progression-graph__choice-action"
                label={`${action} ${choice.label} in graph`}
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
                onClick={(event) =>
                  connection
                    ? onLocate(connection)
                    : onShow(choice, direction, event.currentTarget)
                }
              />
              {edge && !navigation ? (
                <RelationshipRow
                  label={choice.label}
                  description={description}
                  ariaLabel={
                    choice.kind === "access"
                      ? connectionLabel(edge, contents)
                      : choice.label
                  }
                  onSelect={() => onView(choice, edge)}
                />
              ) : (
                <>
                  <div className="progression-graph__choice-label">
                    {navigation ? (
                      <AtlasLink
                        {...recordDestination({
                          recordKey: navigation.record_key,
                          selection: navigation,
                        })}
                        onClick={(event) => onReference(event, navigation)}
                      >
                        {choice.label}
                      </AtlasLink>
                    ) : (
                      choice.label
                    )}
                    {description && (
                      <span className="progression-graph__route-description">
                        {description}
                      </span>
                    )}
                  </div>
                  {edge && (
                    <InlineIconButton
                      className="progression-graph__choice-view"
                      label={
                        choice.kind === "access"
                          ? connectionLabel(edge, contents)
                          : choice.label
                      }
                      title={
                        choice.kind === "access" ? "Inspect connection" : "Select card"
                      }
                      aria-description={
                        choice.kind === "access" ? "Inspect connection" : "Select card"
                      }
                      icon={<ChevronRight size={14} aria-hidden="true" />}
                      onClick={() => onView(choice, edge)}
                      tooltip={false}
                    />
                  )}
                </>
              )}
            </div>
            {choice.kind === "prerequisite" && choice.clause.children.length > 0 && (
              <AccessRequirements
                requirements={choice.clause.children}
                onReference={onReference}
              />
            )}
            {choice.kind === "access" &&
              choice.route.notes?.map((note, index) => (
                <div
                  key={index}
                  className="progression-graph__choice-label progression-graph__meta"
                >
                  {note}
                </div>
              ))}
            {choice.kind === "access" &&
              choice.route.browse?.map((browse) => (
                <RecordBrowseLink key={browse.label} predicate={browse.predicate}>
                  {browse.label}
                </RecordBrowseLink>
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
    !inspection?.rows.length &&
    !inspection?.pending &&
    !inspection?.error &&
    !canExpand &&
    !collapsible &&
    !operation &&
    status !== "checking" &&
    !children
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
          {inspection &&
            !inspection.pending &&
            !inspection.error &&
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
          {inspection?.pending && (
            <LoadingStatus
              className="progression-graph__meta"
              label={`Checking ${directionLabel}…`}
            />
          )}
        </div>
      </div>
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

function GraphRequirements({
  graph,
  target,
  onSelect,
}: {
  graph: GraphContents;
  target: string;
  onSelect: (id: string) => void;
}) {
  const entries = [...graph.relations.values()].filter(
    (edge) => edge.target === target && !edge.reference && !edge.accessOnly,
  );
  return (
    <ul className="progression-graph__rows">
      {entries.map(({ id, source }) => {
        const item = graph.items.get(source)!;
        const group = item.kind === "all_of" || item.kind === "any_of";
        return (
          <li key={id}>
            {group ? (
              <>
                <strong className="progression-graph__group">{item.label}</strong>
                <GraphRequirements graph={graph} target={source} onSelect={onSelect} />
              </>
            ) : (
              <RelationshipRow label={item.label} onSelect={() => onSelect(source)} />
            )}
          </li>
        );
      })}
    </ul>
  );
}
