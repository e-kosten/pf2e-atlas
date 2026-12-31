import { useGraphInputMode } from "./graphInputPreference";
import { Graph } from "@antv/x6";
import { cardHost, cardShape } from "./progressionGraphCardHosts";
import { zoomTransform } from "d3-zoom";
import {
  attachGraphGestures,
  edgeView,
  focusConnectionButton,
  moveConnectionFocus,
  zoomBounds,
  mouseConnectorRadius,
} from "./progressionGraphGestures";
import { LocateFixed, Maximize, Minus, Plus } from "lucide-react";
import {
  useEffectEvent,
  useId,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
  type Ref,
} from "react";
import { createPortal } from "react-dom";
import {
  RemoveGroupConnections,
  SharedConnections,
  type FollowGraphEntry,
} from "./ProgressionGraphInspector";
import {
  displayedCard,
  type DrawnGroup,
  displayedConnector,
  displayedTreatment,
} from "./progressionGraphDisplay";
import type { GraphItem } from "./progressionGraphModel";
import { GraphRemovalCheck } from "./ProgressionGraphRemoval";
import "./progressionGraphSchedule.css";
import { optionSummary } from "./ProgressionRelationship";
import { CardMenu, QuickAdd } from "./ProgressionGraphEdits";
import { PaneIconButton } from "../ui/actions/PaneAction";
import {
  focusGraphCard,
  focusGraphConnector,
  frameGraphExpansion,
  initialGraphView,
  reorientGraphCamera,
  reorientGraphConnector,
  revealGraphCard,
  revealGraphControl,
  type ExpansionFraming,
  type GraphCamera,
  type GraphViewport,
  type PaintedGraph,
} from "./progressionGraphCamera";
import { cardIdForControl, cardLabel, scheduleFlow } from "./progressionGraphCards";
import { connectorGeometry, connectorMayCross } from "./progressionGraphConnectors";
import {
  GraphNavigation,
  type NavigationActions,
  type NavigationCamera,
} from "./GraphNavigation";
import type { GraphViews } from "./useGraphViews";
import {
  nodeCenter,
  navigationCards,
  neighbor,
  centerOf,
  viewAt,
} from "./progressionGraphNavigation";
import { graphSubject } from "./progressionGraphModel";
import { cardContext, connectionStyles } from "./progressionGraphPresentation";
import type { GraphOrientation } from "./progressionGraphOrientation";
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
type CameraActions = NavigationCamera & {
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
};

const restoringFocus = new WeakSet<Element>();

export function restoreGraphCardFocus(card: HTMLElement) {
  restoringFocus.add(card);
  try {
    card.focus({ preventScroll: true });
  } finally {
    restoringFocus.delete(card);
  }
}

const motionTime = 180;
const viewportStyle = { "--progression-motion": `${motionTime}ms` } as CSSProperties;

export function ProgressionGraphCanvas({
  dedicated,
  views,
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
  selectedRelation,
  follow,
  getCamera,
  initialCenter,
  onVisible,
  onSelect,
  onSelectConnector,
  onCamera,
  onCameraInput,
  onExpansionOverflow,
}: {
  follow: FollowGraphEntry;
  selectedRelation?: string;
  dedicated: boolean;
  views: GraphViews;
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
  onVisible: (ids: string[]) => void;
  onSelect: (id: string) => void;
  onSelectConnector: (id?: string, origin?: ConnectorSelectionOrigin) => void;
  onCamera: (camera: GraphCamera, settled: boolean) => void;
  onCameraInput: () => void;
  onExpansionOverflow: (offscreen: boolean) => void;
}) {
  const mode = useGraphInputMode();
  const input = useEffectEvent(() => ({ dedicated, mode }));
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
  const styledConnectors = useRef(new Set<string>());
  const relationList = useRef<HTMLUListElement>(null);
  const graphControls = useRef<HTMLDivElement>(null);
  const focusedControl = useRef<HTMLButtonElement>(null);
  const skipConnectionReveal = useRef(false);
  const cards = useMemo(() => navigationCards(layout), [layout]);
  const { activeCard, setActiveCard } = views;
  const current =
    cards.find((card) => card.id === activeCard) ??
    cards.find((card) => card.id === selected) ??
    cards[0];
  const [rovingId, setRovingId] = useState<string>();
  const [focusedEdgeId, setFocusedEdgeId] = useState<string>();
  const [firstVisibleEdgeId, setFirstVisibleEdgeId] = useState<string>();
  const [portals, setPortals] = useState(new Map<string, HTMLElement>());
  const saveCamera = useEffectEvent(onCamera);
  const navigation = useRef<NavigationActions>(null);
  const registerInput = useEffectEvent(() => {
    navigation.current?.interrupt();
    onCameraInput();
  });
  const [line, setLine] = useState<{
    edge: ProgressionEdge;
    version: symbol;
    x: number;
    y: number;
    keyboard: boolean;
  }>();
  const shared =
    line?.version === frameVersion && layout.edges.includes(line.edge)
      ? line
      : undefined;
  if (line && !shared) setLine(undefined);
  function openConnector(
    id: string | undefined,
    origin: ConnectorSelectionOrigin,
    point?: { clientX: number; clientY: number },
  ) {
    const edge = id && layout.edges.find((e) => e.id === id && e.group);
    const element = host.current;
    if (!edge || !element) {
      setLine(undefined);
      onSelectConnector(id, origin);
      return;
    }
    const bounds = element.getBoundingClientRect();
    const box =
      graph.current && edgeView(graph.current, edge.id)?.getConnection()?.bbox();
    const view = zoomTransform(element);
    const x = point
      ? point.clientX - bounds.left
      : box
        ? view.applyX(box.x + box.width / 2)
        : bounds.width / 2;
    const y = point
      ? point.clientY - bounds.top
      : box
        ? view.applyY(box.y + box.height / 2)
        : bounds.height / 2;
    setLine({
      edge,
      version: frameVersion,
      keyboard: origin === "keyboard",
      x: Math.max(1, Math.min(bounds.width - 1, x)),
      y: Math.max(1, Math.min(bounds.height - 1, y)),
    });
  }
  const selectConnector = useEffectEvent(openConnector);
  const takeExpansion = useEffectEvent(consumeExpansion);
  const reportOverflow = useEffectEvent(onExpansionOverflow);
  const selectedCard = useEffectEvent(() => selected);
  const selectedConnector = useEffectEvent(() => ({ connector, selectedRelation }));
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
          if (size.memberBoxes)
            return [...size.memberBoxes].flatMap(([slot, box]) =>
              intersectsViewport(
                { x: position.x + box.x, y: position.y + box.y },
                box,
                transform,
                width,
                height,
              )
                ? [slot]
                : [],
            );
          if (data.kind !== "group" && !graphSubject(data)) return [];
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
        const node = displayedCard(layout, id);
        if (node) camera.current?.focus(node);
      },
      focusConnectorControl(id, options) {
        return focusConnectionButton(
          relationList.current,
          displayedConnector(layout, id)?.id ?? id,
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
    let frame = 0;
    let center = transferred.current ? undefined : transferCenter();
    const savedCamera = readCamera();
    restoredGraph.current = savedCamera?.painted;
    fitOnMount.current = !center && !savedCamera;
    const { move, restore, by, detach } = attachGraphGestures({
      element,
      instance,
      drawing: () => renderedGraph.current,
      input,
      registerInput: () => registerInput(),
      selectConnector: (id, point) => selectConnector(id, "pointer", point),
      reportCamera,
    });
    function reportCamera(settled: boolean, transform = zoomTransform(element)) {
      // The fullscreen portal can mount before it has a size. Do not
      // replace a pending transfer with X6's temporary identity transform.
      if (center) return;
      const painted = renderedGraph.current;
      if (painted) {
        const viewport = { x: transform.x, y: transform.y, zoom: transform.k };
        saveCamera({ viewport, painted }, settled);
        navigation.current?.report(viewport, viewportSize(), settled);
      }
      // Keep the camera current during a gesture, but only rebuild branch
      // availability and the keyboard entry point once movement ends.
      if (settled) refreshVisibility();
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
      read() {
        const size = viewportSize(),
          viewport = currentView();
        return { viewport, size, center: centerOf(viewport, size) };
      },
      position(center, live) {
        const view = viewAt(center, viewportSize());
        if (live) move(view, true);
        else restore(view);
      },
      preview(node, height) {
        const size = viewportSize();
        const view = focusGraphCard(node, {
          ...size,
          height: Math.max(1, size.height - height),
        });
        restore(view);
      },
      fit,
      by,
      reveal(node) {
        const view = currentView();
        const size = viewportSize();
        let next = revealGraphCard(node, size, view);
        // Keyboard navigation should not put a focused card under the map.
        const map =
          element.parentElement?.querySelector<SVGSVGElement>(".progression-map");
        if (map && map.checkVisibility({ visibilityProperty: true })) {
          const corner = map.getBoundingClientRect();
          const host = element.getBoundingClientRect();
          const right = next.x + (node.position.x + node.size.width) * next.zoom;
          const bottom = next.y + (node.position.y + node.size.height) * next.zoom;
          if (right > corner.left - host.left && bottom > corner.top - host.top) {
            next = revealGraphCard(
              node,
              { ...size, height: Math.max(1, corner.top - host.top) },
              next,
            );
          }
        }
        translate(view, next);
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
          transferred.current = true;
          center = undefined;
          restore({
            x: size.width / 2 - x * zoom,
            y: size.height / 2 - y * zoom,
            zoom,
          });
        } else if (
          previousSize &&
          renderedGraph.current &&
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
              ? cardIdForControl(focused)
              : undefined;
          const node = id && displayedCard(renderedGraph.current.layout, id);
          translate(view, node ? revealGraphCard(node, size, resized) : resized);
        }
        previousSize = size;
      }
      navigation.current?.report(currentView(), size, true);
      refreshVisibility();
    }
    // The heading buttons are portaled into X6. Listen on the DOM viewport
    // so both stack and schedule controls are visible before Enter opens a prompt.
    function revealHeading({ target }: FocusEvent) {
      if (
        !(target instanceof HTMLElement) ||
        !target.matches(".progression-graph__remove-group:not(:active)") ||
        restoringFocus.has(target)
      )
        return;
      // During a reflow the button's DOM rect still follows its moving stack.
      // Finish just that translation before measuring the confirmation anchor.
      for (const animation of target.closest(".x6-node")?.getAnimations() ?? []) {
        if (
          animation instanceof CSSTransition &&
          animation.transitionProperty === "transform"
        )
          animation.finish();
      }
      const host = element.getBoundingClientRect();
      const { x, y, width, height } = target.getBoundingClientRect();
      const view = currentView();
      const next = revealGraphControl(
        { x: x - host.x, y: y - host.y, width, height },
        viewportSize(),
        view,
      );
      if (next !== view) {
        registerInput();
        translate(view, next);
      }
    }
    function trackActiveCard({ target }: FocusEvent) {
      const id = target instanceof HTMLElement && cardIdForControl(target);
      if (id) setActiveCard(id);
    }
    element.addEventListener("focusin", trackActiveCard);
    element.addEventListener("focusin", revealHeading);
    const observer = new ResizeObserver(resize);
    observer.observe(element);
    resize();
    const edges = renderedEdges.current;
    return () => {
      element.removeEventListener("focusin", trackActiveCard);
      element.removeEventListener("focusin", revealHeading);
      detach();
      observer.disconnect();
      cancelAnimationFrame(frame);
      window.clearTimeout(motionTimer.current);
      delete element.dataset.layoutMotion;
      renderedGraph.current = null;
      camera.current = null;
      graph.current = null;
      edges.clear();
      instance.dispose();
    };
  }, [setActiveCard]);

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
          const portal = cardHost(existing);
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
        const portal = cardHost(cell);
        portal.style.width = `${size.width}px`;
        portal.style.height = `${size.height}px`;
        nextPortals.set(id, portal);
        instance.addNode(cell);
      }
      for (const edge of layout.edges) {
        const geometry = connectorGeometry(edge)!;
        const visible = !hiddenEdges?.has(edge.id);
        const dash = connectionStyles[displayedTreatment(edge)].dash ?? null;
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
    const jump = views.motion.current;
    if (jump && (jump.revision === layoutRevision || jump.revision === frameVersion)) {
      views.motion.current = undefined;
      const node = jump.id && displayedCard(layout, jump.id);
      if (jump.center) {
        const anchor = jump.relative && displayedCard(layout, jump.relative.id);
        if (anchor && jump.relative) {
          const now = nodeCenter(anchor);
          camera.current?.position({
            x: jump.center.x + now.x - jump.relative.x,
            y: jump.center.y + now.y - jump.relative.y,
            zoom: jump.center.zoom,
          });
        } else camera.current?.position(jump.center);
      } else if (node) {
        if (jump.fit) camera.current?.fit(node);
        else camera.current?.focus(node);
      }
      if (jump.focus && jump.id) {
        const id = jump.id;
        const intent = new AbortController();
        for (const event of ["pointerdown", "wheel", "keydown", "touchmove"])
          window.addEventListener(event, () => intent.abort(), {
            capture: true,
            signal: intent.signal,
          });
        requestAnimationFrame(() => {
          if (intent.signal.aborted) return;
          intent.abort();
          if (
            renderedGraph.current?.layoutRevision !== jump.revision ||
            !host.current?.clientWidth ||
            host.current.closest("[inert]")
          )
            return;
          const target = cardButton(id);
          if (target) {
            if (!jump.center) host.current.scrollIntoView({ block: "nearest" });
            restoreGraphCardFocus(target);
          }
        });
      }
    } else if (fitOnMount.current) {
      fitOnMount.current = false;
      const id = selectedCard();
      camera.current?.fit(displayedCard(layout, id));
    } else if (rearranged) {
      const { connector, selectedRelation } = selectedConnector();
      if (connector) {
        const before = displayedConnector(
          basis.layout,
          selectedRelation ?? connector.id,
        );
        camera.current?.reorientConnector(before, connector);
      } else {
        const id = selectedCard();
        const after = displayedCard(layout, id);
        if (after) {
          const before = displayedCard(basis.layout, id);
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
  }, [frameVersion, layout, layoutRevision, orientation, views.motion]);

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
      styles.set(
        displayedConnector(layout, id)?.id ?? id,
        "progression-graph__highlight-connector",
      );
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

  function adjustCamera(action: (controls: CameraActions) => void, jump = false) {
    const controls = camera.current;
    if (!controls) return;
    navigation.current?.interrupt();
    onCameraInput();
    const from = controls.read().center;
    action(controls);
    if (jump) views.remember(from, controls.read().center);
  }
  function fit() {
    adjustCamera((controls) => controls.fit(), true);
  }
  function focusSelected() {
    adjustCamera((controls) => {
      if (connector) controls.focusConnector(connector, layout);
      else {
        const node = displayedCard(layout, selected);
        if (node) controls.focus(node);
      }
    }, true);
  }
  function cardButton(id: string) {
    return host.current?.querySelector<HTMLButtonElement>(
      `[data-graph-node="${CSS.escape(id)}"]`,
    );
  }
  function choose(id: string) {
    const button = cardButton(id);
    if (!button) return;
    restoreGraphCardFocus(button);
    onSelect(id);
  }

  const onKey = useEffectEvent((event: KeyboardEvent) => {
    const { target, key } = event;
    if (
      event.defaultPrevented ||
      event.isComposing ||
      event.ctrlKey ||
      event.metaKey ||
      event.altKey ||
      (event.shiftKey && key !== "+") ||
      !(target instanceof HTMLButtonElement)
    )
      return;
    if (target.closest("[data-card-menu-open]")) return;
    const id = target.dataset.graphNode;
    if (!id && !target.dataset.graphConnection && !target.dataset.quickFor) return;
    if (id && (key.startsWith("Arrow") || key === "[" || key === "]")) {
      event.preventDefault();
      const next = neighbor(cards, id, key);
      if (next) cardButton(next)?.focus({ preventScroll: true });
      return;
    }
    if (event.repeat && key !== "+" && key !== "-") return;
    switch (key.toLowerCase()) {
      case "a": {
        if (!id) return;
        host.current
          ?.querySelector<HTMLButtonElement>(`[data-quick-for="${CSS.escape(id)}"]`)
          ?.click();
        break;
      }
      case "0":
        fit();
        break;
      case "f":
        focusSelected();
        break;
      case "m":
        navigation.current?.toggleMap();
        break;
      case "/":
        navigation.current?.openFind();
        break;
      case "+":
      case "-":
        adjustCamera((c) => c.by(key === "+" ? 1.2 : 1 / 1.2));
        break;
      default:
        return;
    }
    event.preventDefault();
  });
  useLayoutEffect(() => {
    const viewport = host.current!;
    const handle = (event: KeyboardEvent) => onKey(event);
    viewport.addEventListener("keydown", handle);
    return () => viewport.removeEventListener("keydown", handle);
  }, []);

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
              onClick={fit}
            />
            <PaneIconButton
              label="Focus selected"
              icon={<LocateFixed size={15} />}
              onClick={focusSelected}
            />
          </div>
          {layoutControl}
          <GraphNavigation
            ref={navigation}
            host={host}
            camera={camera}
            views={views}
            dedicated={dedicated}
            cards={cards}
            selected={selected}
            layout={layout}
            connector={connector}
            select={choose}
            registerInput={onCameraInput}
            restoreCardFocus={restoreGraphCardFocus}
          />
        </div>
        {toolbar}
      </div>
      <div
        className="progression-graph__viewport"
        data-dedicated={dedicated || undefined}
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
                onKeyDown={(event) =>
                  moveConnectionFocus(
                    event,
                    edge.id,
                    layout.edges,
                    graph.current,
                    relationList.current,
                    skipConnectionReveal,
                  )
                }
                onClick={() => {
                  if (graph.current?.getCellById(edge.id)?.isVisible())
                    openConnector(edge.id, "keyboard");
                }}
              >
                {edge.ariaLabel}
              </button>
            </li>
          ))}
        </ul>
        <div ref={drawing} />
        <SharedConnections
          line={shared}
          follow={follow}
          close={() => setLine(undefined)}
          restore={(id) =>
            focusConnectionButton(relationList.current, id, skipConnectionReveal, false)
          }
          inspect={(id) => onSelectConnector(id, "keyboard")}
        />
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
            node.data.kind === "group" && node.data.role === "schedule" ? (
              <ProgressionSchedule
                id={node.id}
                group={node.data}
                activeCard={current?.id}
                tabIndex={current?.group === node.id ? 0 : -1}
                orientation={orientation}
                selected={selected}
                highlight={highlight?.nodes}
                connector={connector}
                selectedRelation={selectedRelation}
                focused={focusedConnection}
                onSelect={onSelect}
                reveal={(id) => {
                  const slot = displayedCard(layout, id);
                  onCameraInput();
                  if (slot) camera.current?.reveal(slot);
                }}
              />
            ) : node.data.kind === "group" ? (
              <div
                className="progression-graph__choices"
                role="group"
                aria-label={node.data.label}
                data-connection-focus={
                  node.id === focusedConnection?.target ||
                  node.id === focusedConnection?.source
                    ? ""
                    : undefined
                }
                style={{ "--choice-columns": node.size.columns ?? 1 } as CSSProperties}
              >
                <div className="progression-graph__choice-heading">
                  <strong>{node.data.label}</strong>
                  <RemoveGroupConnections
                    groupId={node.id}
                    heading
                    tabIndex={current?.group === node.id ? 0 : -1}
                  />
                </div>
                {node.data.members.map(({ id, item, relation }) => {
                  return (
                    <ProgressionCard
                      key={id}
                      compact
                      tabIndex={current?.id === id ? 0 : -1}
                      node={{
                        id,
                        data: item,
                        ariaLabel: [item.label, cardContext(item)]
                          .filter(Boolean)
                          .join(", "),
                      }}
                      selected={selected === id}
                      endpoint={
                        !!highlight?.nodes.has(id) || selectedRelation === relation.id
                      }
                      connectionFocus={false}
                      onSelect={() => onSelect(id)}
                      onFocus={(event) => {
                        if (
                          !restoringFocus.has(event.target) &&
                          event.target.matches(":focus-visible")
                        ) {
                          const card = displayedCard(layout, id);
                          onCameraInput();
                          if (card) camera.current?.reveal(card);
                        }
                      }}
                    />
                  );
                })}
              </div>
            ) : (
              <ProgressionCard
                tabIndex={current?.id === node.id ? 0 : -1}
                node={{ id: node.id, data: node.data, ariaLabel: node.ariaLabel }}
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
                onFocus={(event) => {
                  if (
                    !restoringFocus.has(event.target) &&
                    event.target.matches(":focus-visible")
                  ) {
                    onCameraInput();
                    camera.current?.reveal(node);
                  }
                }}
              />
            ),
            portal,
            node.id,
          )
        );
      })}
    </>
  );
}

function ProgressionSchedule({
  id,
  group,
  activeCard,
  tabIndex,
  orientation,
  selected,
  highlight,
  selectedRelation,
  focused,
  connector,
  onSelect,
  reveal,
}: {
  id: string;
  group: DrawnGroup;
  activeCard?: string;
  tabIndex: number;
  orientation: GraphOrientation;
  selected: string;
  highlight?: Set<string>;
  selectedRelation?: string;
  focused?: ProgressionEdge;
  connector?: ProgressionEdge;
  onSelect: (id: string) => void;
  reveal: (id: string) => void;
}) {
  return (
    <div
      className="progression-graph__node progression-graph__schedule"
      data-flow={scheduleFlow(group, orientation)}
      data-connection-focus={focused?.target === id ? "" : undefined}
      role="group"
      aria-label={group.label}
    >
      <div className="progression-graph__schedule-heading">
        {group.label}
        <span className="progression-graph__by-level">By level</span>
        <RemoveGroupConnections groupId={id} heading tabIndex={tabIndex} />
      </div>
      <div className="progression-graph__slots">
        {group.members.map(({ id: slot, item, relation }) => {
          const active = selected === slot;
          const order = slot === activeCard ? 0 : -1;
          const endpoint =
            highlight?.has(slot) ||
            connector?.fromRow === slot ||
            selectedRelation === relation.id;
          return (
            <div
              key={slot}
              className="progression-graph__slot"
              data-slot={slot}
              data-selected={active ? "" : undefined}
              data-connector-endpoint={endpoint ? "" : undefined}
              data-connection-focus={focused?.fromRow === slot ? "" : undefined}
              onFocus={(event) => {
                if (
                  event.currentTarget.contains(event.target) &&
                  !restoringFocus.has(event.target) &&
                  event.target.matches(":focus-visible")
                )
                  reveal(slot);
              }}
            >
              <CardMenu id={slot}>
                <button
                  type="button"
                  className="progression-graph__slot-level"
                  tabIndex={order}
                  data-graph-node={slot}
                  title={item.label}
                  aria-label={item.label}
                  aria-pressed={active}
                  onClick={() => onSelect(slot)}
                >
                  {item.offerMaximum}
                </button>
              </CardMenu>
              <QuickAdd tabIndex={order} id={slot} label={item.label} />
              <GraphRemovalCheck tabIndex={order} id={slot} label={item.label} />
            </div>
          );
        })}
      </div>
    </div>
  );
}

function ProgressionCard({
  node: { id, ariaLabel, data },
  compact = false,
  tabIndex,
  selected,
  endpoint,
  connectionFocus,
  onSelect,
  onFocus,
}: {
  compact?: boolean;
  tabIndex: number;
  node: { id: string; ariaLabel: string; data: GraphItem };
  selected: boolean;
  endpoint: boolean;
  connectionFocus: boolean;
  onSelect: () => void;
  onFocus?: React.FocusEventHandler<HTMLDivElement>;
}) {
  const context = cardContext(data);
  const summary = optionSummary(data.optionCount);
  const descriptionId = useId();
  const hasDirections = graphSubject(data) !== undefined;
  return (
    <div
      className="progression-graph__node"
      data-kind={data.kind}
      onFocus={(event) => {
        if (
          event.target instanceof HTMLElement &&
          event.currentTarget.contains(event.target)
        )
          onFocus?.(event);
      }}
      data-selected={selected ? "" : undefined}
      data-connector-endpoint={endpoint ? "" : undefined}
      data-connection-focus={connectionFocus ? "" : undefined}
      data-directions={hasDirections ? "" : undefined}
    >
      <CardMenu id={id}>
        <button
          type="button"
          className="progression-graph__card"
          tabIndex={tabIndex}
          data-graph-node={id}
          aria-label={ariaLabel}
          aria-describedby={summary ? descriptionId : undefined}
          aria-pressed={selected}
          onClick={onSelect}
        >
          <span className="progression-graph__label" title={data.label}>
            {cardLabel(data)}
          </span>
          {compact && summary && (
            <span hidden id={descriptionId}>
              {summary}
            </span>
          )}
          {!compact && (context || summary) && (
            <span className="progression-graph__meta">
              {context}
              {context && summary && " · "}
              {summary && <span id={descriptionId}>{summary}</span>}
            </span>
          )}
        </button>
      </CardMenu>
      <GraphRemovalCheck tabIndex={tabIndex} id={id} label={data.label} />
      {hasDirections && (
        <div className="progression-graph__directions">
          <QuickAdd tabIndex={tabIndex} id={id} label={data.label} />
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
