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
  ArrowLeftFromLine,
  ArrowRightFromLine,
  ArrowUpFromLine,
  ArrowDownFromLine,
  Plus,
} from "lucide-react";
import {
  useEffectEvent,
  useId,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
  type Ref,
} from "react";
import { createPortal } from "react-dom";
import { optionSummary } from "./ProgressionRelationship";
import { loadingFeedbackDelay } from "../ui/LoadingStatus";
import { PaneIconButton } from "../ui/actions/PaneAction";
import {
  focusGraphCard,
  focusGraphConnector,
  frameGraphExpansion,
  initialGraphView,
  reorientGraphCamera,
  reorientGraphConnector,
  revealGraphCard,
  type ExpansionFraming,
  type GraphCamera,
  type GraphViewport,
  type PaintedGraph,
} from "./progressionGraphCamera";
import { cardLabel } from "./progressionGraphCards";
import { connectorGeometry, connectorMayCross } from "./progressionGraphConnectors";
import {
  graphDirections,
  graphSubject,
  type GraphDirection,
} from "./progressionGraphModel";
import {
  cardContext,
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
  focusCard: (id: string) => void;
  focusConnectorControl: (id: string, options?: { reveal?: boolean }) => boolean;
};

export type ConnectorSelectionOrigin = "pointer" | "keyboard";
type CameraActions = {
  fit: (initial?: ProgressionNode) => void;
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

const cardShape = "atlas-progression-card";
const cardHosts = new WeakMap<Cell, HTMLElement>();
Shape.HTML.register({
  shape: cardShape,
  effect: [],
  html: (cell) => cardHosts.get(cell)!,
});

const zoomBounds: [number, number] = [0.23, 1.5];
const mouseConnectorRadius = 8;
const touchConnectorRadius = 14;
const gestureSlop = 5;
const motionTime = 180;
const viewportStyle = { "--progression-motion": `${motionTime}ms` } as CSSProperties;

export function ProgressionGraphCanvas({
  layout,
  orientation,
  frameVersion,
  layoutRevision,
  consumeExpansion,
  layoutControl,
  toolbar,
  ref,
  selected,
  highlight,
  connector,
  getCamera,
  initialCenter,
  keepCenterOnResize,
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
  layoutControl: ReactNode;
  toolbar: ReactNode;
  ref?: Ref<ProgressionCanvasActions>;
  selected: string;
  highlight?: { nodes: Set<string>; edges: Set<string> };
  connector?: ProgressionEdge;
  getCamera: () => GraphCamera | undefined;
  initialCenter?: GraphViewport;
  keepCenterOnResize: boolean;
  branches: ReadonlyMap<string, ReadonlyMap<GraphDirection, BranchStatus>>;
  onVisible: (ids: string[]) => void;
  onExpand: (
    id: string,
    direction: GraphDirection,
    trigger: HTMLElement,
    inspect: boolean,
  ) => void;
  onSelect: (id: string) => void;
  onSelectConnector: (id?: string, origin?: ConnectorSelectionOrigin) => void;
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
  const preserveCenter = useEffectEvent(() => keepCenterOnResize);
  const renderedEdges = useRef(new Map<string, ProgressionEdge>());
  const styledConnectors = useRef(new Set<string>());
  const relationList = useRef<HTMLUListElement>(null);
  const graphControls = useRef<HTMLDivElement>(null);
  const focusedControl = useRef<HTMLButtonElement>(null);
  const skipConnectionReveal = useRef(false);
  const [rovingId, setRovingId] = useState<string>();
  const [focusedEdgeId, setFocusedEdgeId] = useState<string>();
  const [firstVisibleEdgeId, setFirstVisibleEdgeId] = useState<string>();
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
      const active = rovingId ?? connector?.id;
      if (!layout.edges.some(({ id }) => id === active)) {
        const instance = graph.current;
        const first =
          instance &&
          layout.edges.find(({ id }) => {
            const view = edgeView(instance, id);
            const box = view?.getConnection()?.bbox();
            return (
              view?.cell.isVisible() &&
              box &&
              intersectsViewport(box, box, transform, width, height)
            );
          });
        setFirstVisibleEdgeId(first?.id);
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
      focusCard(id) {
        const node = layout.nodes.find((entry) => entry.id === id);
        if (node) camera.current?.focus(node);
      },
      focusConnectorControl(id, options) {
        return focusConnectionButton(
          relationList.current,
          id,
          skipConnectionReveal,
          options?.reveal,
        );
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
    let mousePress: CanvasPress | undefined;
    let touchPress: CanvasPress | undefined;
    const touchPointers = new Set<number>();
    let blankRelease: CanvasRelease | undefined;
    let doubleZoom: CanvasRelease | undefined;
    let handledRelease: CanvasRelease | undefined;
    let frame = 0;
    let center = transferred.current ? undefined : transferCenter();
    transferred.current ||= !!center;
    const savedCamera = readCamera();
    restoredGraph.current = savedCamera?.painted;
    fitOnMount.current = !center && !savedCamera;
    const gestures = zoom<HTMLDivElement, unknown>()
      .scaleExtent(zoomBounds)
      .filter((event: MouseEvent | TouchEvent) => {
        if (mousePress || event.type === "mousedown") return false;
        const buttonDown = "button" in event && event.button !== 0;
        if (event.type === "dblclick" || event.type === "touchend") {
          const release = doubleZoom;
          doubleZoom = undefined;
          const point = "changedTouches" in event ? event.changedTouches[0] : event;
          return Boolean(
            release &&
            release.drawing === renderedGraph.current &&
            (event.type === "touchend"
              ? release.pointerType === "touch"
              : release.pointerType !== "touch") &&
            event.timeStamp - release.time < 750 &&
            point &&
            distance(release, point) <= gestureSlop &&
            !buttonDown &&
            !event.ctrlKey,
          );
        }
        const button = buttonAtEvent(event);
        if (
          button &&
          (event.type !== "touchstart" || !button.hasAttribute("data-graph-node"))
        )
          return false;
        return event.type === "wheel"
          ? event.ctrlKey || event.metaKey
          : !buttonDown && !event.ctrlKey;
      })
      .on("zoom.atlas", ({ sourceEvent, transform }) => {
        if (sourceEvent) registerInput();
        if (instance.scale().sx !== transform.k)
          instance.scale(transform.k, transform.k);
        instance.translate(transform.x, transform.y);
        reportCamera(false, transform);
      })
      .on("end.atlas", ({ transform }) => {
        if (!mousePress) reportCamera(true, transform);
      });
    surface.call(gestures);

    // D3 keeps its touchstart/end bookkeeping while capture owns the movement slop.
    const listeners = new AbortController();
    const options = { signal: listeners.signal };
    element.addEventListener("pointerdown", startPress, options);
    element.addEventListener("pointermove", movePress, options);
    element.addEventListener("pointerup", endPress, options);
    element.addEventListener("pointercancel", endPress, options);
    element.addEventListener("lostpointercapture", endPress, options);
    element.addEventListener("touchmove", gateTouchMove, { ...options, capture: true });
    element.addEventListener("mousedown", preventTouchMouseDown, options);
    element.addEventListener("click", suppressHandledClick, {
      ...options,
      capture: true,
    });
    window.addEventListener("blur", cancelInput, options);

    function resetDoubleZoom() {
      blankRelease = undefined;
      doubleZoom = undefined;
    }

    function startPress(event: PointerEvent) {
      handledRelease = undefined;
      doubleZoom = undefined;
      const touch = event.pointerType === "touch";
      if (touch) {
        touchPointers.add(event.pointerId);
        if (touchPointers.size > 1) {
          if (touchPress) touchPress.dragged = true;
          resetDoubleZoom();
          return;
        }
      } else if (mousePress) {
        return;
      }

      const drawing = renderedGraph.current;
      const point = { clientX: event.clientX, clientY: event.clientY };
      // WebKit can adjust the native target toward a card adjacent to a line.
      const target = touch
        ? document.elementFromPoint(point.clientX, point.clientY)
        : event.target;
      const card = isCardTarget(target);
      const connector =
        drawing && !card && !event.button
          ? connectorAt(
              instance,
              drawing.layout.edges.map(({ id }) => id),
              point.clientX,
              point.clientY,
              touch ? touchConnectorRadius : mouseConnectorRadius,
            )
          : undefined;
      const blank =
        !card &&
        !connector &&
        !event.button &&
        !element.hasAttribute("data-layout-motion");
      if (!blank) resetDoubleZoom();
      const press: CanvasPress = {
        ...point,
        pointerType: event.pointerType,
        time: event.timeStamp,
        id: event.pointerId,
        drawing,
        connector,
        blank,
        origin: point,
        dragged: false,
      };
      if (touch) {
        touchPress = press;
        return;
      }
      if (event.button || event.ctrlKey || card) return;
      event.preventDefault();
      element.setPointerCapture(event.pointerId);
      mousePress = press;
    }

    function crossSlop(press: CanvasPress, point: CanvasPoint) {
      if (press.dragged) return true;
      if (distance(press.origin, point) <= gestureSlop) return false;
      press.dragged = true;
      resetDoubleZoom();
      return true;
    }

    function movePress(event: PointerEvent) {
      if (event.pointerType === "touch") {
        if (touchPress?.id === event.pointerId) crossSlop(touchPress, event);
        return;
      }
      const press = mousePress;
      if (press?.id !== event.pointerId) return;
      if (!(event.buttons & 1)) {
        resetDoubleZoom();
        finishMousePress(press);
        return;
      }
      const wasDragging = press.dragged;
      if (!crossSlop(press, event)) return;
      if (!wasDragging) {
        registerInput();
        element.dataset.panning = "";
      }
      const { k } = zoomTransform(element);
      const dx = (event.clientX - press.clientX) / k;
      const dy = (event.clientY - press.clientY) / k;
      press.clientX = event.clientX;
      press.clientY = event.clientY;
      if (dx || dy) surface.call(gestures.translateBy, dx, dy);
    }

    function gateTouchMove(event: TouchEvent) {
      const point = event.touches[0];
      if (
        event.touches.length === 1 &&
        point &&
        touchPress &&
        !crossSlop(touchPress, point)
      )
        event.stopImmediatePropagation();
    }

    function preventTouchMouseDown(event: MouseEvent) {
      if (
        handledRelease?.pointerType === "touch" &&
        event.timeStamp - handledRelease.time <= 750
      )
        event.preventDefault();
    }

    function suppressHandledClick(event: MouseEvent) {
      // A touch compatibility click can have adjusted coordinates in WebKit.
      // A new pointer press clears the receipt, and keyboard clicks have no detail.
      if (
        !event.detail ||
        !handledRelease ||
        event.timeStamp - handledRelease.time > 750 ||
        (handledRelease.pointerType !== "touch" &&
          distance(handledRelease, event) > mouseConnectorRadius)
      )
        return;
      handledRelease = undefined;
      event.preventDefault();
      event.stopImmediatePropagation();
    }

    function activateRelease(press: CanvasPress, event: PointerEvent) {
      const release = {
        clientX: event.clientX,
        clientY: event.clientY,
        pointerType: event.pointerType,
        drawing: press.drawing,
        time: event.timeStamp,
      };
      const touch = event.pointerType === "touch";
      const target = document.elementFromPoint(release.clientX, release.clientY);
      const valid =
        event.type === "pointerup" &&
        !crossSlop(press, release) &&
        press.drawing &&
        press.drawing === renderedGraph.current &&
        target &&
        element.contains(target);

      if (
        valid &&
        !modified(event) &&
        press.connector &&
        instance.getCellById(press.connector)?.isVisible()
      ) {
        handledRelease = release;
        resetDoubleZoom();
        selectConnector(press.connector, "pointer");
      } else if (
        valid &&
        press.blank &&
        !isCardTarget(target) &&
        !element.hasAttribute("data-layout-motion")
      ) {
        if (
          blankRelease?.drawing === release.drawing &&
          blankRelease?.pointerType === release.pointerType
        ) {
          doubleZoom = release;
        }
        blankRelease = release;
        if (!modified(event)) selectConnector(undefined, "pointer");
      } else {
        resetDoubleZoom();
        if (event.type === "pointerup" && (press.dragged || (touch && press.connector)))
          handledRelease = release;
      }
    }

    function endPress(event: PointerEvent) {
      if (event.pointerType === "touch") {
        if (!touchPointers.delete(event.pointerId)) return;
        const press = touchPress;
        if (event.type !== "pointerup") {
          if (press) press.dragged = true;
          resetDoubleZoom();
        }
        if (!touchPointers.size) {
          touchPress = undefined;
          if (press) activateRelease(press, event);
        }
        return;
      }
      const press = mousePress;
      if (press?.id !== event.pointerId) return;
      finishMousePress(press);
      activateRelease(press, event);
    }

    function cancelInput() {
      touchPointers.clear();
      touchPress = undefined;
      handledRelease = undefined;
      resetDoubleZoom();
      if (mousePress) finishMousePress(mousePress);
    }

    function finishMousePress(press: CanvasPress) {
      mousePress = undefined;
      delete element.dataset.panning;
      if (element.hasPointerCapture(press.id)) element.releasePointerCapture(press.id);
      if (press.dragged) reportCamera(true);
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
    function fit(initial?: ProgressionNode) {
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
      const fitted = {
        x: (clientWidth - width * scale) / 2 - x * scale,
        y: (clientHeight - height * scale) / 2 - y * scale,
        zoom: scale,
      };
      const view = initial ? initialGraphView(initial, viewportSize(), fitted) : fitted;
      restore(view);
      if (initial) {
        reportOverflow(
          width * view.zoom > clientWidth || height * view.zoom > clientHeight,
        );
      }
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
    let previousSize: ReturnType<typeof viewportSize> | undefined;
    function resize() {
      const size = viewportSize();
      if (size.width && size.height) {
        if (center) {
          const { x, y, zoom } = center;
          center = undefined;
          restore({
            x: size.width / 2 - x * zoom,
            y: size.height / 2 - y * zoom,
            zoom,
          });
        } else if (
          previousSize &&
          renderedGraph.current &&
          preserveCenter() &&
          (previousSize.width !== size.width || previousSize.height !== size.height)
        ) {
          const view = currentView();
          const resized = {
            x: view.x + (size.width - previousSize.width) / 2,
            y: view.y + (size.height - previousSize.height) / 2,
            zoom: view.zoom,
          };
          const focused = document.activeElement;
          const id =
            focused instanceof HTMLElement && element.contains(focused)
              ? focused.closest<HTMLElement>("[data-graph-node]")?.dataset.graphNode
              : undefined;
          const node = renderedGraph.current.layout.nodes.find(
            (node) => node.id === id,
          );
          translate(view, node ? revealGraphCard(node, size, resized) : resized);
        }
        previousSize = size;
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
            cell.attr("line/data-source", edge.source);
            cell.attr("line/data-target", edge.target);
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
                "data-source": edge.source,
                "data-target": edge.target,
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
      const id = selectedCard();
      camera.current?.fit(layout.nodes.find((node) => node.id === id));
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

  const focusedConnection = layout.edges.find(({ id }) => id === focusedEdgeId);
  const rovingConnection =
    layout.edges.find(({ id }) => id === rovingId) ??
    connector ??
    layout.edges.find(({ id }) => id === firstVisibleEdgeId) ??
    layout.edges[0];

  useLayoutEffect(() => {
    const previous = focusedControl.current;
    if (!previous || previous.isConnected) return;
    focusedControl.current = null;
    // Removing a focused native button does not always send a blur event.
    setFocusedEdgeId(undefined);
    if (previous.ownerDocument.activeElement === previous.ownerDocument.body) {
      graphControls.current?.querySelector("button")?.focus({ preventScroll: true });
    }
  }, [layout]);

  useLayoutEffect(() => {
    const instance = graph.current!;
    const styles = new Map<string, string>();
    for (const id of highlight?.edges ?? [])
      styles.set(id, "progression-graph__highlight-connector");
    if (connector) styles.set(connector.id, "progression-graph__selected-connector");
    if (focusedConnection)
      styles.set(
        focusedConnection.id,
        [styles.get(focusedConnection.id), "progression-graph__focused-connector"]
          .filter(Boolean)
          .join(" "),
      );

    const prior = styledConnectors.current;
    for (const id of new Set([...prior, ...styles.keys()])) {
      const edge = instance.getCellById(id);
      if (!edge?.isEdge()) continue;
      const classes = styles.get(id);
      edge.setZIndex(classes ? 1 : 0);
      edge.attr("line/stroke", classes ? "var(--selection-border)" : "var(--muted)");
      edge.attr("line/class", classes ?? "");
    }
    styledConnectors.current = new Set(styles.keys());
  }, [connector, focusedConnection, layout, highlight]);

  function focusConnection(edge: ProgressionEdge, button: HTMLButtonElement) {
    focusedControl.current = button;
    setRovingId(edge.id);
    setFocusedEdgeId(edge.id);
    const instance = graph.current;
    const element = host.current;
    const view = instance && edgeView(instance, edge.id);
    const box = view?.getConnection()?.bbox();
    if (skipConnectionReveal.current || !box || !element) return;
    const { x, y, k } = zoomTransform(element);
    if (
      !intersectsViewport(
        box,
        box,
        { x, y, zoom: k },
        element.clientWidth,
        element.clientHeight,
      )
    ) {
      onCameraInput();
      camera.current?.focusConnector(edge, layout, true);
    }
  }

  function moveConnectionFocus(
    event: React.KeyboardEvent<HTMLButtonElement>,
    id: string,
  ) {
    const key = event.key;
    const backwards = key === "ArrowUp" || key === "ArrowLeft";
    const forwards = key === "ArrowDown" || key === "ArrowRight";
    if (!backwards && !forwards && key !== "Home" && key !== "End") return;
    event.preventDefault();
    const instance = graph.current;
    const edges = layout.edges.filter((edge) =>
      instance?.getCellById(edge.id)?.isVisible(),
    );
    const current = edges.findIndex((edge) => edge.id === id);
    if (current < 0) return;
    const next =
      key === "Home"
        ? edges[0]
        : key === "End"
          ? edges[edges.length - 1]
          : edges[(current + (backwards ? edges.length - 1 : 1)) % edges.length];
    if (next)
      focusConnectionButton(relationList.current, next.id, skipConnectionReveal);
  }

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
            ref={graphControls}
            role="group"
            aria-label="Graph controls"
          >
            <PaneIconButton
              label="Zoom In"
              icon={<Plus size={15} />}
              onClick={() => adjustCamera((controls) => controls.by(1.2))}
            />
            <PaneIconButton
              label="Zoom Out"
              icon={<Minus size={15} />}
              onClick={() => adjustCamera((controls) => controls.by(1 / 1.2))}
            />
            <PaneIconButton
              label="Fit View"
              icon={<Maximize size={15} />}
              onClick={() => adjustCamera((controls) => controls.fit())}
            />
            <PaneIconButton
              label="Focus selected"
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
        <ul
          className="progression-graph__relation-text"
          aria-label="Graph connections"
          ref={relationList}
        >
          {layout.edges.map((edge) => (
            <li key={edge.id}>
              <button
                type="button"
                data-graph-connection={edge.id}
                tabIndex={edge.id === rovingConnection?.id ? 0 : -1}
                aria-pressed={edge.id === connector?.id}
                onFocus={(event) => focusConnection(edge, event.currentTarget)}
                onBlur={(event) => {
                  if (focusedControl.current === event.currentTarget) {
                    focusedControl.current = null;
                    setFocusedEdgeId(undefined);
                  }
                }}
                onKeyDown={(event) => moveConnectionFocus(event, edge.id)}
                onClick={() => {
                  if (graph.current?.getCellById(edge.id)?.isVisible())
                    onSelectConnector(edge.id, "keyboard");
                }}
              >
                {edge.ariaLabel}
              </button>
            </li>
          ))}
        </ul>
        <div ref={drawing} />
        {focusedConnection && (
          <div className="progression-graph__connection-focus-label" aria-hidden="true">
            {focusedConnection.ariaLabel}
          </div>
        )}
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
              selected={selected === node.id}
              endpoint={
                highlight?.nodes.has(node.id) ||
                node.id === connector?.source ||
                node.id === connector?.target
              }
              connectionFocus={
                node.id === focusedConnection?.source ||
                node.id === focusedConnection?.target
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
    </>
  );
}

function focusConnectionButton(
  list: HTMLUListElement | null,
  id: string,
  skipReveal: { current: boolean },
  reveal = true,
) {
  const button = list?.querySelector<HTMLButtonElement>(
    `[data-graph-connection="${CSS.escape(id)}"]`,
  );
  if (!button) return false;
  skipReveal.current = !reveal;
  try {
    button.focus({ preventScroll: true });
  } finally {
    skipReveal.current = false;
  }
  return button.ownerDocument.activeElement === button;
}

type CanvasPoint = { clientX: number; clientY: number };

type CanvasRelease = CanvasPoint & {
  pointerType: string;
  drawing: PaintedGraph | null;
  time: number;
};

type CanvasPress = CanvasRelease & {
  id: number;
  connector?: string;
  blank: boolean;
  origin: CanvasPoint;
  dragged: boolean;
};

function distance(origin: CanvasPoint, point: CanvasPoint) {
  return Math.hypot(point.clientX - origin.clientX, point.clientY - origin.clientY);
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
  connectionFocus,
  directions,
  onSelect,
  onExpand,
  onFocus,
}: {
  node: ProgressionNode;
  orientation: GraphOrientation;
  selected: boolean;
  endpoint: boolean;
  connectionFocus: boolean;
  directions?: ReadonlyMap<GraphDirection, BranchStatus>;
  onSelect: () => void;
  onExpand: (direction: GraphDirection, trigger: HTMLElement, inspect: boolean) => void;
  onFocus: React.FocusEventHandler<HTMLButtonElement>;
}) {
  const context = cardContext(data);
  const summary = optionSummary(data.optionCount);
  const descriptionId = useId();
  const hasDirections = graphSubject(data) !== undefined;
  const Prerequisites = orientation === "left-to-right" ? ChevronLeft : ChevronUp;
  const Dependents = orientation === "left-to-right" ? ChevronRight : ChevronDown;
  const Incoming =
    orientation === "left-to-right" ? ArrowLeftFromLine : ArrowUpFromLine;
  const Outgoing =
    orientation === "left-to-right" ? ArrowRightFromLine : ArrowDownFromLine;
  return (
    <div
      className="progression-graph__node"
      data-kind={data.kind}
      data-selected={selected ? "" : undefined}
      data-connector-endpoint={endpoint ? "" : undefined}
      data-connection-focus={connectionFocus ? "" : undefined}
      data-directions={hasDirections ? "" : undefined}
    >
      <button
        type="button"
        className="progression-graph__card"
        data-graph-node={id}
        aria-label={ariaLabel}
        aria-describedby={summary ? descriptionId : undefined}
        aria-pressed={selected}
        onClick={onSelect}
        onFocus={onFocus}
      >
        <span className="progression-graph__label" title={data.label}>
          {cardLabel(data)}
        </span>
        {(context || summary) && (
          <span className="progression-graph__meta">
            {context}
            {context && summary && " · "}
            {summary && <span id={descriptionId}>{summary}</span>}
          </span>
        )}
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
            const InspectIcon = direction === "up" ? Incoming : Outgoing;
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
                    <InspectIcon size={14} />
                  ) : direction === "up" ? (
                    <Prerequisites size={15} />
                  ) : (
                    <Dependents size={15} />
                  )
                }
                onFocus={onFocus}
                tooltip={inspect}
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
