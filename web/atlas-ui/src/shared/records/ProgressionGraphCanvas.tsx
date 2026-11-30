import {
  Graph,
  Shape,
  type Cell,
  type EdgeMetadata,
  type TerminalData,
} from "@antv/x6";
import { select } from "d3-selection";
import { zoom, zoomIdentity, zoomTransform } from "d3-zoom";
import { ChevronDown, ChevronUp, Maximize, Minus, Plus } from "lucide-react";
import {
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
  type CSSProperties,
} from "react";
import { createPortal } from "react-dom";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { cardLabel, cardMetadata } from "./progressionGraphCards";
import { graphDirections, type GraphDirection } from "./progressionGraphModel";
import type { BranchStatus } from "./progressionGraphSession";
import {
  edgeStyle,
  type GraphLayout,
  type ProgressionEdge,
  type ProgressionNode,
  type Side,
} from "./progressionGraphLayout";

export type GraphViewport = { x: number; y: number; zoom: number };
type CameraActions = {
  fit: () => void;
  by: (factor: number) => void;
  reveal: (node: ProgressionNode) => void;
  revealResults: (nodes: ProgressionNode[]) => void;
  refreshVisibility: () => void;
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

const directions: Record<Side, string> = {
  up: "top",
  down: "bottom",
  left: "left",
  right: "right",
};
const zoomBounds: [number, number] = [0.23, 1.5];
const motionTime = 180;
const viewportStyle = { "--progression-motion": `${motionTime}ms` } as CSSProperties;

export function ProgressionGraphCanvas({
  layout,
  reveal,
  selected,
  getCamera,
  initialCenter,
  branches,
  onVisible,
  onExpand,
  onSelect,
  onCamera,
}: {
  layout: GraphLayout;
  reveal?: readonly string[];
  selected: string;
  getCamera: () => GraphViewport | undefined;
  initialCenter?: GraphViewport;
  branches: ReadonlyMap<string, ReadonlyMap<GraphDirection, BranchStatus>>;
  onVisible: (ids: string[]) => void;
  onExpand: (id: string, direction: GraphDirection, trigger: HTMLElement) => void;
  onSelect: (id: string) => void;
  onCamera: (camera: GraphViewport, settled: boolean) => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const drawing = useRef<HTMLDivElement>(null);
  const graph = useRef<Graph>(null);
  const camera = useRef<CameraActions>(null);
  const transferred = useRef(false);
  const fitOnMount = useRef(false);
  const renderedLayout = useRef<GraphLayout>(null);
  const motionTimer = useRef<number>(undefined);
  const readCamera = useEffectEvent(getCamera);
  const transferCenter = useEffectEvent(() => initialCenter);
  const renderedEdges = useRef(new Map<string, ProgressionEdge>());
  const [portals, setPortals] = useState(new Map<string, HTMLElement>());
  const saveCamera = useEffectEvent(onCamera);
  const reportVisibleNodes = useEffectEvent(
    (transform: GraphViewport, width: number, height: number) => {
      if (!width || !height) {
        onVisible([]);
        return;
      }
      onVisible(
        layout.nodes.flatMap(({ id, data, position, size }) => {
          if (!data.navigation) return [];
          return intersectsViewport(position, size, transform, width, height)
            ? [id]
            : [];
        }),
      );
    },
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
      preventDefaultBlankAction: false,
      preventDefaultMouseDown: false,
      async: false,
    });
    graph.current = instance;
    const surface = select(element);
    let pan: { id: number; x: number; y: number } | undefined;
    let frame = 0;
    let center = transferred.current ? undefined : transferCenter();
    transferred.current ||= !!center;
    const savedCamera = center ? undefined : readCamera();
    fitOnMount.current = !center && !savedCamera;
    const gestures = zoom<HTMLDivElement, unknown>()
      .scaleExtent(zoomBounds)
      .filter((event: MouseEvent) => {
        if (event.type === "mousedown" || startsOnButton(event)) return false;
        return event.type === "wheel"
          ? event.ctrlKey || event.metaKey
          : !event.button && !event.ctrlKey;
      })
      .on("zoom.atlas", ({ transform }) => {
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
    window.addEventListener("blur", finishPan, options);

    function startPan(event: PointerEvent) {
      if (
        pan ||
        event.pointerType === "touch" ||
        event.button ||
        event.ctrlKey ||
        startsOnButton(event)
      )
        return;
      event.preventDefault();
      element.setPointerCapture(event.pointerId);
      pan = { id: event.pointerId, x: event.clientX, y: event.clientY };
      element.dataset.panning = "";
    }
    function movePan(event: PointerEvent) {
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
      surface.call(gestures.translateBy, dx, dy);
    }
    function finishPointerPan(event: PointerEvent) {
      if (event.pointerId === pan?.id) finishPan();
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
      saveCamera({ x: transform.x, y: transform.y, zoom: transform.k }, settled);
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
    function fit() {
      instance.zoomToFit({ padding: 26, minScale: zoomBounds[0], maxScale: 1 });
      const { tx, ty } = instance.translate();
      move({ x: tx, y: ty, zoom: instance.scale().sx });
    }
    function revealDistance(node: ProgressionNode, view: GraphViewport) {
      return {
        x: overflowDelta(
          node.position.x * view.zoom + view.x,
          node.size.width * view.zoom,
          element.clientWidth,
        ),
        y: overflowDelta(
          node.position.y * view.zoom + view.y,
          node.size.height * view.zoom,
          element.clientHeight,
        ),
      };
    }
    function reveal(node: ProgressionNode) {
      const view = zoomTransform(element);
      const { x, y } = revealDistance(node, { x: view.x, y: view.y, zoom: view.k });
      if (x || y) move({ x: view.x + x, y: view.y + y, zoom: view.k });
    }
    function revealResults(nodes: ProgressionNode[]) {
      if (!nodes.length || !element.clientWidth || !element.clientHeight) return;
      const { k, x, y } = zoomTransform(element);
      const view = { zoom: k, x, y };
      if (
        nodes.some(({ position, size }) =>
          intersectsViewport(
            position,
            size,
            view,
            element.clientWidth,
            element.clientHeight,
          ),
        )
      )
        return;
      const closest = nodes.reduce((best, candidate) => {
        const a = revealDistance(best, view);
        const b = revealDistance(candidate, view);
        return Math.hypot(b.x, b.y) < Math.hypot(a.x, a.y) ? candidate : best;
      });
      reveal(closest);
    }
    camera.current = {
      fit,
      by: (factor) => surface.call(gestures.scaleBy, factor),
      reveal,
      revealResults,
      refreshVisibility,
    };
    if (savedCamera) move(savedCamera);
    function resize() {
      if (center && element.clientWidth && element.clientHeight) {
        const { x, y, zoom } = center;
        center = undefined;
        move({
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
      renderedLayout.current = null;
      camera.current = null;
      graph.current = null;
      edges.clear();
      instance.dispose();
    };
  }, []);

  useLayoutEffect(() => {
    const instance = graph.current!;
    const element = host.current!;
    const previous = renderedLayout.current;
    const hiddenEdges =
      previous && !window.matchMedia("(prefers-reduced-motion: reduce)").matches
        ? movingEdges(previous, layout)
        : new Set<string>();
    window.clearTimeout(motionTimer.current);
    if (hiddenEdges.size) element.dataset.layoutMotion = "";
    else delete element.dataset.layoutMotion;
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
          zIndex: 1,
        });
        const portal = document.createElement("div");
        portal.style.width = `${size.width}px`;
        portal.style.height = `${size.height}px`;
        cardHosts.set(cell, portal);
        nextPortals.set(id, portal);
        instance.addNode(cell);
      }
      for (const edge of layout.edges) {
        const visible = !hiddenEdges?.has(edge.id);
        const cell = instance.getCellById(edge.id);
        if (cell?.isEdge()) {
          const old = renderedEdges.current.get(edge.id);
          if (
            !old ||
            old.data?.route !== edge.data?.route ||
            old.sourceHandle !== edge.sourceHandle ||
            old.targetHandle !== edge.targetHandle
          ) {
            const { source, target, vertices, router, connector } = edgeGeometry(edge);
            cell.setSource(source);
            cell.setTarget(target);
            cell.setVertices(vertices);
            cell.setRouter(router);
            cell.setConnector(connector);
          }
          cell.setVisible(visible);
        } else {
          instance.addEdge({
            id: edge.id,
            ...edgeGeometry(edge),
            visible,
            zIndex: 0,
            attrs: {
              line: {
                stroke: "var(--muted)",
                strokeWidth: edgeStyle.strokeWidth,
                strokeDasharray: edge.alternative ? "2 4" : null,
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

    renderedLayout.current = layout;
    if (fitOnMount.current) {
      fitOnMount.current = false;
      camera.current?.fit();
    } else if (previous && previous !== layout && reveal?.length) {
      const ids = new Set(reveal);
      camera.current?.revealResults(layout.nodes.filter(({ id }) => ids.has(id)));
    }
    if (hiddenEdges.size) {
      motionTimer.current = window.setTimeout(() => {
        delete element.dataset.layoutMotion;
        instance.batchUpdate("progression-motion", () => {
          for (const id of hiddenEdges) instance.getCellById(id)?.setVisible(true);
        });
      }, motionTime);
    }
    camera.current?.refreshVisibility();
  }, [layout, reveal]);

  return (
    <>
      <div className="progression-graph__viewport" ref={host} style={viewportStyle}>
        <div ref={drawing} />
      </div>
      <div
        className="progression-graph__controls"
        role="group"
        aria-label="Graph controls"
      >
        <PaneIconButton
          label="Zoom In"
          tooltip={false}
          icon={<Plus size={15} />}
          onClick={() => camera.current?.by(1.2)}
        />
        <PaneIconButton
          label="Zoom Out"
          tooltip={false}
          icon={<Minus size={15} />}
          onClick={() => camera.current?.by(1 / 1.2)}
        />
        <PaneIconButton
          label="Fit View"
          tooltip={false}
          icon={<Maximize size={15} />}
          onClick={() => camera.current?.fit()}
        />
      </div>
      {layout.nodes.map((node) => {
        const portal = portals.get(node.id);
        return (
          portal &&
          createPortal(
            <ProgressionCard
              node={node}
              directions={branches.get(node.id)}
              selected={selected === node.id}
              onSelect={() => onSelect(node.id)}
              onExpand={(direction, trigger) => onExpand(node.id, direction, trigger)}
              onFocus={(event) => {
                if (
                  !restoringFocus.has(event.currentTarget) &&
                  event.currentTarget.matches(":focus-visible")
                )
                  camera.current?.reveal(node);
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

function startsOnButton(event: Event) {
  return event.target instanceof Element && event.target.closest("button");
}

function ProgressionCard({
  node: { id, ariaLabel, data },
  selected,
  directions,
  onSelect,
  onExpand,
  onFocus,
}: {
  node: ProgressionNode;
  selected: boolean;
  directions?: ReadonlyMap<GraphDirection, BranchStatus>;
  onSelect: () => void;
  onExpand: (direction: GraphDirection, trigger: HTMLElement) => void;
  onFocus: React.FocusEventHandler<HTMLButtonElement>;
}) {
  const metadata = cardMetadata(data);
  return (
    <div
      className="progression-graph__node"
      data-kind={data.kind}
      data-selected={selected ? "" : undefined}
      data-directions={data.navigation ? "" : undefined}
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
      {data.navigation && (
        <div className="progression-graph__directions">
          {graphDirections.map((direction) => {
            const branch = directions?.get(direction);
            const retry = branch?.status === "failed" && branch.confirmed;
            if (branch?.status !== "ready" && branch?.status !== "pending" && !retry)
              return null;
            const label =
              direction === "up"
                ? `${retry ? "Retry prerequisites for" : "Expand prerequisites for"} ${data.label}`
                : `${retry ? "Retry dependents of" : "Expand dependents of"} ${data.label}`;
            return (
              <PaneIconButton
                key={direction}
                data-direction={direction}
                label={label}
                loading={branch.status === "pending"}
                icon={
                  direction === "up" ? (
                    <ChevronUp size={15} />
                  ) : (
                    <ChevronDown size={15} />
                  )
                }
                onFocus={onFocus}
                tooltip={false}
                onClick={(event) => onExpand(direction, event.currentTarget)}
              />
            );
          })}
        </div>
      )}
    </div>
  );
}

function overflowDelta(start: number, size: number, viewport: number) {
  const gutter = 12;
  if (size + 2 * gutter > viewport) return (viewport - size) / 2 - start;
  if (start < gutter) return gutter - start;
  if (start + size > viewport - gutter) return viewport - gutter - start - size;
  return 0;
}

function edgeGeometry(edge: ProgressionEdge): Required<
  Pick<EdgeMetadata, "vertices" | "router" | "connector">
> & {
  source: TerminalData;
  target: TerminalData;
} {
  const route = edge.data?.route;
  const connector = { name: "rounded", args: { radius: edgeStyle.cornerRadius } };
  if (route && route.length >= 2) {
    const target = route[route.length - 1];
    const approach = route[route.length - 2];
    const distance = Math.hypot(approach.x - target.x, approach.y - target.y);
    const trim =
      edge.arrow && distance ? Math.min(edgeStyle.arrowGap / distance, 0.5) : 0;
    return {
      source: route[0],
      target: {
        x: target.x + (approach.x - target.x) * trim,
        y: target.y + (approach.y - target.y) * trim,
      },
      vertices: route.slice(1, -1),
      router: "normal",
      connector,
    };
  }
  const from = directions[edge.sourceHandle ?? "down"];
  const to = directions[edge.targetHandle ?? "up"];
  return {
    source: { cell: edge.source, anchor: { name: from }, connectionPoint: "anchor" },
    target: {
      cell: edge.target,
      anchor: { name: to },
      connectionPoint: {
        name: "anchor",
        args: { offset: edge.arrow ? edgeStyle.arrowGap : 0 },
      },
    },
    vertices: [],
    router: {
      name: "manhattan",
      args: { startDirections: [from], endDirections: [to] },
    },
    connector,
  };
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
  const moved = new Set(
    after.nodes.flatMap(({ id, position, size }) => {
      const old = positions.get(id);
      return old &&
        (old.position.x !== position.x ||
          old.position.y !== position.y ||
          old.size.width !== size.width ||
          old.size.height !== size.height)
        ? [id]
        : [];
    }),
  );
  if (!moved.size) return moved;
  const previousEdges = new Set(before.edges.map(({ id }) => id));
  return new Set(
    after.edges
      .filter(
        ({ id, source, target }) =>
          !previousEdges.has(id) || moved.has(source) || moved.has(target),
      )
      .map(({ id }) => id),
  );
}
