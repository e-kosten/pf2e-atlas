import { EdgeView, Graph, Shape, type Cell } from "@antv/x6";
import { select } from "d3-selection";
import { zoom, zoomIdentity, zoomTransform } from "d3-zoom";
import {
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  LocateFixed,
  Maximize,
  Minus,
  PanelRightOpen,
  Plus,
} from "lucide-react";
import {
  useEffectEvent,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type FocusEvent,
  type ReactNode,
  type Ref,
} from "react";
import { createPortal } from "react-dom";
import { loadingFeedbackDelay } from "../ui/LoadingStatus";
import { PaneIconButton } from "../ui/actions/PaneAction";
import {
  focusGraphCard,
  focusGraphConnector,
  frameGraphExpansion,
  reorientGraphCamera,
  reorientGraphConnector,
  revealGraphCard,
  type ExpansionFraming,
  type GraphCamera,
  type GraphViewport,
  type PaintedGraph,
} from "./progressionGraphCamera";
import { cardLabel, cardMetadata } from "./progressionGraphCards";
import { connectorGeometry, connectorMayCross } from "./progressionGraphConnectors";
import {
  graphDirections,
  graphSubject,
  type GraphDirection,
} from "./progressionGraphModel";
import {
  connectionStyles,
  connectionTreatment,
  downstreamConnections,
} from "./progressionGraphPresentation";
import type { GraphOrientation } from "./progressionGraphOrientation";
import type { BranchStatus } from "./progressionGraphSession";
import {
  edgeStyle,
  type Box,
  type GraphLayout,
  type ProgressionEdge,
  type ProgressionNode,
} from "./progressionGraphLayout";

export type ProgressionCanvasActions = {
  revealCard: (id: string) => void;
  focusCard: (id: string) => void;
  frameConnector: (id: string) => void;
};
type CameraActions = {
  fit: () => void;
  by: (factor: number) => void;
  reveal: (node: ProgressionNode) => void;
  focus: (node: ProgressionNode) => void;
  focusConnector: (
    edge: ProgressionEdge,
    layout: GraphLayout,
    onlyAsNeeded?: boolean,
  ) => void;
  frame: (expansion: ExpansionFraming, layout: GraphLayout) => boolean;
  reorient: (before: ProgressionNode | undefined, after: ProgressionNode) => void;
  reorientConnector: (
    before: ProgressionEdge | undefined,
    after: ProgressionEdge,
  ) => void;
  settle: () => void;
};

const restoringFocus = new WeakSet<HTMLButtonElement>();

export function restoreGraphCardFocus(card: HTMLButtonElement) {
  restoringFocus.add(card);
  try {
    card.focus({ preventScroll: true });
  } finally {
    restoringFocus.delete(card);
  }
}

export function ignorePointerFocusForTooltip(event: FocusEvent<HTMLButtonElement>) {
  // Pointer and programmatic focus can put a tooltip across another toolbar row.
  if (!event.currentTarget.matches(":focus-visible")) event.stopPropagation();
}

const cardShape = "atlas-progression-card";
const cardHosts = new WeakMap<Cell, HTMLElement>();
Shape.HTML.register({
  shape: cardShape,
  effect: [],
  html: (cell) => cardHosts.get(cell)!,
});

const zoomBounds: [number, number] = [0.23, 1.5];
const mouseConnectorRadius = 8;
const motionTime = 180;
const viewportStyle = { "--progression-motion": `${motionTime}ms` } as CSSProperties;

export function ProgressionGraphCanvas({
  layout,
  orientation,
  frameVersion,
  layoutRevision,
  consumeExpansion,
  showTooltips,
  layoutControl,
  toolbar,
  ref,
  selected,
  connector,
  locatedConnector,
  getCamera,
  initialCenter,
  branches,
  onVisible,
  onExpand,
  onSelect,
  onSelectConnector,
  onCamera,
  onCameraInput,
  onExpansionOverflow,
}: {
  layout: GraphLayout;
  orientation: GraphOrientation;
  frameVersion: symbol;
  layoutRevision?: symbol;
  consumeExpansion: (version: symbol) => ExpansionFraming | undefined;
  showTooltips: boolean;
  layoutControl: ReactNode;
  toolbar: ReactNode;
  ref?: Ref<ProgressionCanvasActions>;
  selected: string;
  connector?: ProgressionEdge;
  locatedConnector?: ProgressionEdge;
  getCamera: () => GraphCamera | undefined;
  initialCenter?: GraphViewport;
  branches: ReadonlyMap<string, ReadonlyMap<GraphDirection, BranchStatus>>;
  onVisible: (ids: string[]) => void;
  onExpand: (
    id: string,
    direction: GraphDirection,
    trigger: HTMLElement,
    inspect: boolean,
  ) => void;
  onSelect: (id: string) => void;
  onSelectConnector: (id?: string) => void;
  onCamera: (camera: GraphCamera, settled: boolean) => void;
  onCameraInput: () => void;
  onExpansionOverflow: (offscreen: boolean) => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const drawing = useRef<HTMLDivElement>(null);
  const graph = useRef<Graph>(null);
  const camera = useRef<CameraActions>(null);
  const transferred = useRef(false);
  const fitOnMount = useRef(false);
  const renderedGraph = useRef<PaintedGraph>(null);
  const restoredGraph = useRef<PaintedGraph>(undefined);
  const motionTimer = useRef<number>(undefined);
  const readCamera = useEffectEvent(getCamera);
  const transferCenter = useEffectEvent(() => initialCenter);
  const renderedEdges = useRef(new Map<string, ProgressionEdge>());
  const styledConnector = useRef<string>(undefined);
  const [portals, setPortals] = useState(new Map<string, HTMLElement>());
  const saveCamera = useEffectEvent(onCamera);
  const registerInput = useEffectEvent(onCameraInput);
  const selectConnector = useEffectEvent(onSelectConnector);
  const takeExpansion = useEffectEvent(consumeExpansion);
  const reportOverflow = useEffectEvent(onExpansionOverflow);
  const selectedCard = useEffectEvent(() => selected);
  const selectedConnector = useEffectEvent(() => connector);
  const reportVisibleNodes = useEffectEvent(
    (transform: GraphViewport, width: number, height: number) => {
      if (!width || !height) {
        onVisible([]);
        return;
      }
      onVisible(
        layout.nodes.flatMap(({ id, data, position, size }) => {
          if (!graphSubject(data)) return [];
          return intersectsViewport(position, size, transform, width, height)
            ? [id]
            : [];
        }),
      );
    },
  );

  useImperativeHandle(
    ref,
    () => ({
      revealCard(id) {
        const node = layout.nodes.find((entry) => entry.id === id);
        if (node) camera.current?.reveal(node);
      },
      focusCard(id) {
        const node = layout.nodes.find((entry) => entry.id === id);
        if (node) camera.current?.focus(node);
      },
      frameConnector(id) {
        const edge = renderedEdges.current.get(id);
        if (edge) camera.current?.focusConnector(edge, layout, true);
      },
    }),
    [layout],
  );

  useLayoutEffect(() => {
    const element = host.current!;
    const instance = new Graph({
      container: drawing.current!,
      width: element.clientWidth || 1,
      height: element.clientHeight || 1,
      // X6 writes dimensions to its container. Observe the surrounding frame.
      autoResize: element,
      interacting: false,
      panning: false,
      scaling: { min: 0, max: zoomBounds[1] },
      preventDefaultBlankAction: false,
      preventDefaultMouseDown: false,
      async: false,
    });
    graph.current = instance;
    const surface = select(element);
    let pan: { id: number; x: number; y: number } | undefined;
    let connectorPress = false;
    let panMoved = false;
    let clickSequenceDragged = false;
    let connectorClick = false;
    const touchPointers = new Set<number>();
    let touchStart: { x: number; y: number } | undefined;
    let touchGesture = false;
    let touchInput = false;
    let suppressTouchClick = false;
    let frame = 0;
    let center = transferred.current ? undefined : transferCenter();
    transferred.current ||= !!center;
    const savedCamera = readCamera();
    restoredGraph.current = savedCamera?.painted;
    fitOnMount.current = !center && !savedCamera;
    const gestures = zoom<HTMLDivElement, unknown>()
      .scaleExtent(zoomBounds)
      .filter((event: MouseEvent) => {
        if (pan || event.type === "mousedown") return false;
        const button = buttonAtEvent(event);
        if (
          button &&
          (event.type !== "touchstart" || !button.hasAttribute("data-graph-node"))
        )
          return false;
        if (
          (event.type === "dblclick" && (clickSequenceDragged || connectorClick)) ||
          (event.type === "touchend" && connectorClick)
        )
          return false;
        return event.type === "wheel"
          ? event.ctrlKey || event.metaKey
          : !event.button && !event.ctrlKey;
      })
      .on("zoom.atlas", ({ sourceEvent, transform }) => {
        if (sourceEvent) registerInput();
        if (instance.scale().sx !== transform.k)
          instance.scale(transform.k, transform.k);
        instance.translate(transform.x, transform.y);
        reportCamera(false, transform);
      })
      .on("end.atlas", ({ transform }) => {
        if (!pan) reportCamera(true, transform);
      });
    surface.call(gestures);

    // Keep mouse and pen drag lifetime on the canvas, even if mouseup is missed.
    const listeners = new AbortController();
    const options = { signal: listeners.signal };
    element.addEventListener("pointerdown", startPan, options);
    element.addEventListener("pointermove", movePan, options);
    element.addEventListener("pointerup", finishPointerPan, options);
    element.addEventListener("pointercancel", finishPointerPan, options);
    element.addEventListener("lostpointercapture", finishPointerPan, options);
    element.addEventListener("mousedown", preventTouchMouseDown, options);
    element.addEventListener("click", trackDragClick, { ...options, capture: true });
    window.addEventListener("blur", cancelInput, options);

    function startPan(event: PointerEvent) {
      touchInput = event.pointerType === "touch";
      suppressTouchClick = false;
      if (touchInput) {
        if (!touchPointers.size) {
          touchStart = { x: event.clientX, y: event.clientY };
          // Touch adjustment can retarget a connector press to a nearby card.
          touchGesture = isCardTarget(
            document.elementFromPoint(event.clientX, event.clientY),
          );
        } else {
          touchGesture = true;
        }
        touchPointers.add(event.pointerId);
        return;
      }
      if (pan) return;
      connectorPress = !event.button && !modified(event) && !isCardTarget(event.target);
      panMoved = false;
      if (event.button || event.ctrlKey || buttonAtEvent(event)) return;
      event.preventDefault();
      element.setPointerCapture(event.pointerId);
      pan = { id: event.pointerId, x: event.clientX, y: event.clientY };
      element.dataset.panning = "";
    }
    function movePan(event: PointerEvent) {
      if (event.pointerType === "touch") {
        if (
          touchStart &&
          Math.hypot(event.clientX - touchStart.x, event.clientY - touchStart.y) > 5
        )
          touchGesture = true;
        return;
      }
      if (event.pointerId !== pan?.id) return;
      if (!(event.buttons & 1)) {
        finishPan();
        return;
      }
      const { k } = zoomTransform(element);
      const dx = (event.clientX - pan.x) / k;
      const dy = (event.clientY - pan.y) / k;
      pan.x = event.clientX;
      pan.y = event.clientY;
      if (!dx && !dy) return;
      if (!panMoved) registerInput();
      panMoved = true;
      surface.call(gestures.translateBy, dx, dy);
    }
    function preventTouchMouseDown(event: MouseEvent) {
      if (suppressTouchClick) event.preventDefault();
    }
    function trackDragClick(event: MouseEvent) {
      if (!event.detail) return;
      if (suppressTouchClick) {
        // WebKit can retarget a tap on the SVG to a nearby HTML card button.
        suppressTouchClick = false;
        event.preventDefault();
        event.stopImmediatePropagation();
        return;
      }
      // The first click can move a connector out from under a native double-click.
      if (touchInput || (event.detail > 1 && connectorClick)) return;
      // Pointer capture can make drag releases count toward a native double-click.
      clickSequenceDragged = panMoved || (event.detail > 1 && clickSequenceDragged);
      panMoved = false;
      connectorClick =
        connectorPress &&
        !clickSequenceDragged &&
        !event.button &&
        !modified(event) &&
        activateConnector(event.clientX, event.clientY, mouseConnectorRadius);
    }
    function activateConnector(clientX: number, clientY: number, radius: number) {
      // Mouse capture retargets the click to the viewport after a canvas press.
      const target = document.elementFromPoint(clientX, clientY);
      if (!target || !element.contains(target) || isCardTarget(target)) return false;
      const connector = connectorAt(
        instance,
        renderedEdges.current.keys(),
        clientX,
        clientY,
        radius,
      );
      if (connector || !element.hasAttribute("data-layout-motion"))
        selectConnector(connector);
      return !!connector;
    }
    function finishPointerPan(event: PointerEvent) {
      if (event.pointerType === "touch") {
        if (!touchPointers.delete(event.pointerId)) return;
        if (event.type !== "pointerup") touchGesture = true;
        if (!touchPointers.size) {
          touchStart = undefined;
          connectorClick =
            !touchGesture &&
            !modified(event) &&
            activateConnector(event.clientX, event.clientY, 14);
          suppressTouchClick = connectorClick;
        }
        return;
      }
      if (event.pointerId === pan?.id) {
        if (event.type !== "pointerup") panMoved = true;
        finishPan();
      }
    }
    function cancelInput() {
      touchPointers.clear();
      touchStart = undefined;
      touchGesture = true;
      if (pan) panMoved = true;
      finishPan();
    }
    function finishPan() {
      if (!pan) return;
      const { id } = pan;
      pan = undefined;
      delete element.dataset.panning;
      if (element.hasPointerCapture(id)) element.releasePointerCapture(id);
      reportCamera(true);
    }
    function reportCamera(settled: boolean, transform = zoomTransform(element)) {
      const painted = renderedGraph.current;
      if (painted) {
        const viewport = { x: transform.x, y: transform.y, zoom: transform.k };
        saveCamera({ viewport, painted }, settled);
      }
      refreshVisibility();
    }
    function refreshVisibility() {
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        const { k, x, y } = zoomTransform(element);
        reportVisibleNodes(
          { x, y, zoom: k },
          element.clientWidth,
          element.clientHeight,
        );
      });
    }
    function move(view: GraphViewport) {
      surface.call(
        gestures.transform,
        zoomIdentity.translate(view.x, view.y).scale(view.zoom),
      );
    }
    function restore(view: GraphViewport) {
      gestures.scaleExtent([Math.min(zoomBounds[0], view.zoom), zoomBounds[1]]);
      move(view);
    }
    function fit() {
      const { x, y, width, height } = instance.getContentArea({
        useCellGeometry: false,
      });
      const { clientWidth, clientHeight } = element;
      if (!width || !height || !clientWidth || !clientHeight) return;
      const padding = 26;
      const scale = Math.min(
        1,
        Math.max(1, clientWidth - 2 * padding) / width,
        Math.max(1, clientHeight - 2 * padding) / height,
      );
      restore({
        x: (clientWidth - width * scale) / 2 - x * scale,
        y: (clientHeight - height * scale) / 2 - y * scale,
        zoom: scale,
      });
    }
    function viewportSize() {
      return { width: element.clientWidth, height: element.clientHeight };
    }
    function currentView(): GraphViewport {
      const { x, y, k } = zoomTransform(element);
      return { x, y, zoom: k };
    }
    function translate(view: GraphViewport, next: GraphViewport) {
      if (next.x !== view.x || next.y !== view.y) move(next);
    }
    camera.current = {
      fit,
      by: (factor) => surface.call(gestures.scaleBy, factor),
      reveal(node) {
        const view = currentView();
        translate(view, revealGraphCard(node, viewportSize(), view));
      },
      focus(node) {
        restore(focusGraphCard(node, viewportSize()));
      },
      focusConnector(edge, layout, onlyAsNeeded) {
        const path = edgeView(instance, edge.id)?.getConnection()?.bbox();
        const viewport = viewportSize();
        if (!path || !viewport.width || !viewport.height) return;
        const endpoints = layout.nodes.filter(
          ({ id }) => id === edge.source || id === edge.target,
        );
        const view = currentView();
        const next = focusGraphConnector(
          path,
          endpoints,
          viewport,
          onlyAsNeeded ? view : undefined,
        );
        if (next.zoom === view.zoom) translate(view, next);
        else restore(next);
      },
      frame(expansion, layout) {
        const viewport = viewportSize();
        if (!viewport.width || !viewport.height) return false;
        const view = currentView();
        const next = frameGraphExpansion(expansion, layout, viewport, view);
        if (!next) return false;
        translate(view, next.view);
        return next.offscreen;
      },
      reorient(before, after) {
        const view = currentView();
        translate(view, reorientGraphCamera(before, after, viewportSize(), view));
      },
      reorientConnector(before, after) {
        const view = currentView();
        translate(view, reorientGraphConnector(before, after, viewportSize(), view));
      },
      settle: () => reportCamera(true),
    };
    if (!center && savedCamera) restore(savedCamera.viewport);
    function resize() {
      if (center && element.clientWidth && element.clientHeight) {
        const { x, y, zoom } = center;
        center = undefined;
        restore({
          x: element.clientWidth / 2 - x * zoom,
          y: element.clientHeight / 2 - y * zoom,
          zoom,
        });
      }
      refreshVisibility();
    }
    const observer = new ResizeObserver(resize);
    observer.observe(element);
    resize();
    const edges = renderedEdges.current;
    return () => {
      listeners.abort();
      observer.disconnect();
      cancelAnimationFrame(frame);
      delete element.dataset.panning;
      surface.on(".zoom", null);
      gestures.on(".atlas", null);
      window.clearTimeout(motionTimer.current);
      delete element.dataset.layoutMotion;
      renderedGraph.current = null;
      camera.current = null;
      graph.current = null;
      edges.clear();
      instance.dispose();
    };
  }, []);

  useLayoutEffect(() => {
    const instance = graph.current!;
    const element = host.current!;
    const previous = renderedGraph.current;
    const basis = previous ?? restoredGraph.current;
    const rearranged =
      basis &&
      (basis.orientation !== orientation || basis.layoutRevision !== layoutRevision);
    const hiddenEdges =
      previous &&
      !rearranged &&
      !element.hasAttribute("data-layout-motion") &&
      !window.matchMedia("(prefers-reduced-motion: reduce)").matches
        ? movingEdges(previous.layout, layout)
        : undefined;
    window.clearTimeout(motionTimer.current);
    element.toggleAttribute("data-instant-layout", !!previous && !hiddenEdges);
    element.toggleAttribute("data-layout-motion", !!hiddenEdges?.size);
    const desired = new Set([...layout.nodes, ...layout.edges].map(({ id }) => id));
    const nextPortals = new Map<string, HTMLElement>();
    instance.batchUpdate("progression", () => {
      for (const cell of instance.getCells()) {
        if (!desired.has(cell.id)) {
          cell.remove();
          renderedEdges.current.delete(cell.id);
        }
      }
      for (const { id, position, size } of layout.nodes) {
        const existing = instance.getCellById(id);
        if (existing?.isNode()) {
          const current = existing.position();
          const bounds = existing.size();
          const portal = cardHosts.get(existing)!;
          if (current.x !== position.x || current.y !== position.y)
            existing.position(position.x, position.y);
          if (bounds.width !== size.width || bounds.height !== size.height) {
            existing.resize(size.width, size.height);
            portal.style.width = `${size.width}px`;
            portal.style.height = `${size.height}px`;
          }
          nextPortals.set(id, portal);
          continue;
        }
        const cell = instance.createNode({
          id,
          shape: cardShape,
          ...position,
          ...size,
          zIndex: 2,
        });
        const portal = document.createElement("div");
        portal.style.width = `${size.width}px`;
        portal.style.height = `${size.height}px`;
        cardHosts.set(cell, portal);
        nextPortals.set(id, portal);
        instance.addNode(cell);
      }
      for (const edge of layout.edges) {
        const geometry = connectorGeometry(edge)!;
        const visible = !hiddenEdges?.has(edge.id);
        const dash = connectionStyles[connectionTreatment(edge)].dash ?? null;
        const cell = instance.getCellById(edge.id);
        if (cell?.isEdge()) {
          const old = renderedEdges.current.get(edge.id);
          if (
            !old ||
            old.data?.route !== edge.data?.route ||
            old.sourceHandle !== edge.sourceHandle ||
            old.targetHandle !== edge.targetHandle
          ) {
            const { source, target, vertices, router, connector } = geometry;
            cell.setSource(source);
            cell.setTarget(target);
            cell.setVertices(vertices);
            cell.setRouter(router);
            cell.setConnector(connector);
          }
          cell.attr("line/strokeDasharray", dash);
          cell.setVisible(visible);
        } else {
          instance.addEdge({
            id: edge.id,
            ...geometry,
            visible,
            zIndex: 0,
            attrs: {
              wrap: {
                strokeWidth: 2 * mouseConnectorRadius,
                vectorEffect: "non-scaling-stroke",
              },
              line: {
                stroke: "var(--muted)",
                strokeWidth: edgeStyle.strokeWidth,
                strokeDasharray: dash,
                targetMarker: edge.arrow
                  ? {
                      tagName: "path",
                      d: `M -${edgeStyle.arrowLength} -${edgeStyle.arrowHalfWidth} L 0 0 L -${edgeStyle.arrowLength} ${edgeStyle.arrowHalfWidth}`,
                      transform: "rotate(0)",
                      refX: 0,
                      fill: "none",
                      strokeLinecap: "round",
                      strokeLinejoin: "round",
                    }
                  : null,
              },
            },
          });
        }
        renderedEdges.current.set(edge.id, edge);
      }
    });
    // Synchronize portal targets after the external canvas has mounted its cells.
    setPortals((current) =>
      current.size === nextPortals.size &&
      [...nextPortals].every(([id, portal]) => current.get(id) === portal)
        ? current
        : nextPortals,
    );

    renderedGraph.current = { orientation, layout, layoutRevision };
    restoredGraph.current = undefined;
    const expansion = takeExpansion(frameVersion);
    if (fitOnMount.current) {
      fitOnMount.current = false;
      camera.current?.fit();
    } else if (rearranged) {
      const connector = selectedConnector();
      if (connector) {
        const before = basis.layout.edges.find((edge) => edge.id === connector.id);
        camera.current?.reorientConnector(before, connector);
      } else {
        const id = selectedCard();
        const after = layout.nodes.find((node) => node.id === id);
        if (after) {
          const before = basis.layout.nodes.find((node) => node.id === id);
          camera.current?.reorient(before, after);
        }
      }
    } else if (expansion) {
      reportOverflow(camera.current?.frame(expansion, layout) ?? false);
    }
    if (hiddenEdges?.size) {
      motionTimer.current = window.setTimeout(() => {
        delete element.dataset.layoutMotion;
        instance.batchUpdate("progression-motion", () => {
          for (const id of hiddenEdges) instance.getCellById(id)?.setVisible(true);
        });
      }, motionTime);
    }
    camera.current?.settle();
  }, [frameVersion, layout, layoutRevision, orientation]);

  useLayoutEffect(() => {
    const instance = graph.current!;
    const id = connector?.id ?? locatedConnector?.id;
    const previous = styledConnector.current;
    if (previous && previous !== id) {
      const edge = instance.getCellById(previous);
      if (edge?.isEdge()) {
        edge.setZIndex(0);
        edge.attr("line/stroke", "var(--muted)");
        edge.attr("line/class", "");
      }
    }
    if (id) {
      const edge = instance.getCellById(id);
      if (edge?.isEdge()) {
        edge.setZIndex(1);
        edge.attr("line/stroke", "var(--selection-border)");
        edge.attr(
          "line/class",
          connector
            ? "progression-graph__selected-connector"
            : "progression-graph__located-connector",
        );
      }
    }
    styledConnector.current = id;
  }, [connector, locatedConnector?.id, layout]);

  function adjustCamera(action: (controls: CameraActions) => void) {
    const controls = camera.current;
    if (!controls) return;
    onCameraInput();
    action(controls);
  }

  return (
    <>
      <div className="progression-graph__toolbar">
        <div className="progression-graph__tools">
          <div
            className="progression-graph__controls"
            role="group"
            aria-label="Graph controls"
          >
            <PaneIconButton
              label="Zoom In"
              tooltip={showTooltips}
              onFocusCapture={ignorePointerFocusForTooltip}
              icon={<Plus size={15} />}
              onClick={() => adjustCamera((controls) => controls.by(1.2))}
            />
            <PaneIconButton
              label="Zoom Out"
              tooltip={showTooltips}
              onFocusCapture={ignorePointerFocusForTooltip}
              icon={<Minus size={15} />}
              onClick={() => adjustCamera((controls) => controls.by(1 / 1.2))}
            />
            <PaneIconButton
              label="Fit View"
              tooltip={showTooltips}
              onFocusCapture={ignorePointerFocusForTooltip}
              icon={<Maximize size={15} />}
              onClick={() => adjustCamera((controls) => controls.fit())}
            />
            <PaneIconButton
              label="Focus selected"
              tooltip={showTooltips}
              onFocusCapture={ignorePointerFocusForTooltip}
              icon={<LocateFixed size={15} />}
              onClick={() =>
                adjustCamera((controls) => {
                  if (connector) {
                    controls.focusConnector(connector, layout);
                  } else {
                    const node = layout.nodes.find(({ id }) => id === selected);
                    if (node) controls.focus(node);
                  }
                })
              }
            />
          </div>
          {layoutControl}
        </div>
        {toolbar}
      </div>
      <div
        className="progression-graph__viewport"
        data-orientation={orientation}
        ref={host}
        style={viewportStyle}
      >
        <div ref={drawing} />
      </div>
      {layout.nodes.map((node) => {
        const portal = portals.get(node.id);
        return (
          portal &&
          createPortal(
            <ProgressionCard
              node={node}
              orientation={orientation}
              directions={branches.get(node.id)}
              showTooltips={showTooltips}
              selected={!connector && selected === node.id}
              endpoint={node.id === connector?.source || node.id === connector?.target}
              located={
                node.id === locatedConnector?.source ||
                node.id === locatedConnector?.target
              }
              onSelect={() => onSelect(node.id)}
              onExpand={(direction, trigger, inspect) =>
                onExpand(node.id, direction, trigger, inspect)
              }
              onFocus={(event) => {
                if (
                  !restoringFocus.has(event.currentTarget) &&
                  event.currentTarget.matches(":focus-visible")
                ) {
                  onCameraInput();
                  camera.current?.reveal(node);
                }
              }}
            />,
            portal,
            node.id,
          )
        );
      })}
      <ul className="progression-graph__relation-text" aria-label="Graph connections">
        {layout.edges.map((edge) => (
          <li key={edge.id}>{edge.ariaLabel}</li>
        ))}
      </ul>
    </>
  );
}

function edgeView(graph: Graph, id: string) {
  const view = graph.findViewByCell(id);
  return EdgeView.isEdgeView(view) ? view : undefined;
}

function connectorAt(
  graph: Graph,
  ids: Iterable<string>,
  clientX: number,
  clientY: number,
  radius: number,
) {
  const point = graph.clientToLocal(clientX, clientY);
  const localRadius = radius / graph.scale().sx;
  let nearest: string | undefined;
  let bestDistance = radius;
  for (const id of ids) {
    const view = edgeView(graph, id);
    if (!view?.cell.isVisible()) continue;
    const path = view.getConnection();
    const bounds = path?.bbox();
    if (!bounds?.inflate(localRadius).containsPoint(point)) continue;
    const closest = view.getClosestPoint(point);
    if (!closest) continue;
    const client = graph.localToClient(closest);
    const distance = Math.hypot(client.x - clientX, client.y - clientY);
    if (distance >= bestDistance) continue;
    nearest = id;
    bestDistance = distance;
  }
  return nearest;
}

function modified(event: MouseEvent) {
  return event.altKey || event.ctrlKey || event.metaKey || event.shiftKey;
}

function isCardTarget(target: EventTarget | null) {
  return target instanceof Element && !!target.closest("button, .x6-node");
}

function buttonAtEvent(event: Event) {
  return event.target instanceof Element && event.target.closest("button");
}

function ProgressionCard({
  node: { id, ariaLabel, data },
  orientation,
  selected,
  endpoint,
  located,
  directions,
  showTooltips,
  onSelect,
  onExpand,
  onFocus,
}: {
  node: ProgressionNode;
  orientation: GraphOrientation;
  selected: boolean;
  endpoint: boolean;
  located: boolean;
  directions?: ReadonlyMap<GraphDirection, BranchStatus>;
  showTooltips: boolean;
  onSelect: () => void;
  onExpand: (direction: GraphDirection, trigger: HTMLElement, inspect: boolean) => void;
  onFocus: React.FocusEventHandler<HTMLButtonElement>;
}) {
  const metadata = cardMetadata(data);
  const hasDirections = graphSubject(data) !== undefined;
  const Prerequisites = orientation === "left-to-right" ? ChevronLeft : ChevronUp;
  const Dependents = orientation === "left-to-right" ? ChevronRight : ChevronDown;
  return (
    <div
      className="progression-graph__node"
      data-kind={data.kind}
      data-selected={selected ? "" : undefined}
      data-connector-endpoint={endpoint ? "" : undefined}
      data-located={located ? "" : undefined}
      data-directions={hasDirections ? "" : undefined}
    >
      <button
        type="button"
        className="progression-graph__card"
        data-graph-node={id}
        aria-label={ariaLabel}
        aria-pressed={selected}
        onClick={onSelect}
        onFocus={onFocus}
      >
        <span className="progression-graph__label" title={data.label}>
          {cardLabel(data)}
        </span>
        {metadata && <span className="progression-graph__meta">{metadata}</span>}
      </button>
      {hasDirections && (
        <div className="progression-graph__directions">
          {graphDirections.map((direction) => {
            const branch = directions?.get(direction);
            const retry = branch?.status === "failed" && branch.confirmed;
            const inspect = branch?.status === "inspect";
            if (
              branch?.status !== "ready" &&
              branch?.status !== "pending" &&
              !retry &&
              !inspect
            )
              return null;
            const action = inspect ? "Inspect" : retry ? "Retry" : "Expand";
            const directionLabel =
              direction === "up" ? "prerequisites" : downstreamConnections;
            const label = `${action} ${directionLabel} for ${data.label}`;
            return (
              <PaneIconButton
                key={direction}
                data-direction={direction}
                label={label}
                title={`${action} ${direction === "up" ? "incoming connections" : downstreamConnections}`}
                loading={
                  branch.status === "pending" ? { delay: loadingFeedbackDelay } : false
                }
                icon={
                  inspect ? (
                    <PanelRightOpen size={14} />
                  ) : direction === "up" ? (
                    <Prerequisites size={15} />
                  ) : (
                    <Dependents size={15} />
                  )
                }
                onFocus={onFocus}
                tooltip={inspect && showTooltips}
                onFocusCapture={ignorePointerFocusForTooltip}
                onClick={(event) => onExpand(direction, event.currentTarget, inspect)}
              />
            );
          })}
        </div>
      )}
    </div>
  );
}

function intersectsViewport(
  position: ProgressionNode["position"],
  size: ProgressionNode["size"],
  view: GraphViewport,
  width: number,
  height: number,
) {
  const x = position.x * view.zoom + view.x;
  const y = position.y * view.zoom + view.y;
  return (
    x < width &&
    y < height &&
    x + size.width * view.zoom > 0 &&
    y + size.height * view.zoom > 0
  );
}

function movingEdges(before: GraphLayout, after: GraphLayout) {
  const positions = new Map(before.nodes.map((node) => [node.id, node]));
  const swept = new Map<string, Box>();
  for (const { id, position, size } of after.nodes) {
    const old = positions.get(id);
    if (
      !old ||
      (old.position.x === position.x &&
        old.position.y === position.y &&
        old.size.width === size.width &&
        old.size.height === size.height)
    )
      continue;
    const x = Math.min(old.position.x, position.x);
    const y = Math.min(old.position.y, position.y);
    swept.set(id, {
      x,
      y,
      width: Math.max(old.position.x + old.size.width, position.x + size.width) - x,
      height: Math.max(old.position.y + old.size.height, position.y + size.height) - y,
    });
  }
  const hidden = new Set<string>();
  if (!swept.size) return hidden;
  const previousEdges = new Set(before.edges.map(({ id }) => id));
  for (const edge of after.edges) {
    if (
      !previousEdges.has(edge.id) ||
      swept.has(edge.source) ||
      swept.has(edge.target)
    ) {
      hidden.add(edge.id);
    } else if ([...swept.values()].some((box) => connectorMayCross(edge, box))) {
      return;
    }
  }
  if (hidden.size && hidden.size === after.edges.length) return;
  return hidden;
}
