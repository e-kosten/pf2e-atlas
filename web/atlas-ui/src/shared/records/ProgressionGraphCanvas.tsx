import {
  Graph,
  Shape,
  type Cell,
  type EdgeMetadata,
  type TerminalData,
} from "@antv/x6";
import { select } from "d3-selection";
import { zoom, zoomIdentity, zoomTransform } from "d3-zoom";
import { Maximize, Minus, Plus } from "lucide-react";
import { useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { PaneIconButton } from "../ui/actions/PaneAction";
import {
  progressionNodeSize,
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
};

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
const arrowClearance = 3;

export function ProgressionGraphCanvas({
  layout,
  hiddenEdges,
  selected,
  initialViewport,
  onSelect,
  onCamera,
}: {
  layout: GraphLayout;
  hiddenEdges?: Set<string>;
  selected: string;
  initialViewport?: GraphViewport;
  onSelect: (id: string) => void;
  onCamera: (camera: GraphViewport, settled: boolean) => void;
}) {
  const host = useRef<HTMLDivElement>(null);
  const drawing = useRef<HTMLDivElement>(null);
  const graph = useRef<Graph>(null);
  const camera = useRef<CameraActions>(null);
  const restore = useRef(initialViewport);
  const initialized = useRef(false);
  const renderedEdges = useRef(new Map<string, ProgressionEdge>());
  const [portals, setPortals] = useState(new Map<string, HTMLElement>());
  const saveCamera = useEffectEvent(onCamera);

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
      if (element.hasPointerCapture(id)) element.releasePointerCapture(id);
      reportCamera(true);
    }
    function reportCamera(settled: boolean, transform = zoomTransform(element)) {
      saveCamera({ x: transform.x, y: transform.y, zoom: transform.k }, settled);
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
    function reveal(node: ProgressionNode) {
      const { tx, ty } = instance.translate();
      const scale = instance.scale().sx;
      const { width, height } = progressionNodeSize(node.data);
      const x = overflowDelta(
        node.position.x * scale + tx,
        width * scale,
        element.clientWidth,
      );
      const y = overflowDelta(
        node.position.y * scale + ty,
        height * scale,
        element.clientHeight,
      );
      if (x || y) move({ x: tx + x, y: ty + y, zoom: scale });
    }
    camera.current = {
      fit,
      by: (factor) => surface.call(gestures.scaleBy, factor),
      reveal,
    };
    if (restore.current) move(restore.current);
    const edges = renderedEdges.current;
    return () => {
      listeners.abort();
      surface.on(".zoom", null);
      gestures.on(".atlas", null);
      initialized.current = false;
      camera.current = null;
      graph.current = null;
      edges.clear();
      instance.dispose();
    };
  }, []);

  useLayoutEffect(() => {
    const instance = graph.current!;
    const desired = new Set([...layout.nodes, ...layout.edges].map(({ id }) => id));
    const nextPortals = new Map<string, HTMLElement>();
    instance.batchUpdate("progression", () => {
      for (const cell of instance.getCells()) {
        if (!desired.has(cell.id)) {
          cell.remove();
          renderedEdges.current.delete(cell.id);
        }
      }
      for (const { id, data, position } of layout.nodes) {
        const bounds = progressionNodeSize(data);
        const existing = instance.getCellById(id);
        if (existing?.isNode()) {
          const current = existing.position();
          if (current.x !== position.x || current.y !== position.y)
            existing.position(position.x, position.y);
          nextPortals.set(id, cardHosts.get(existing)!);
          continue;
        }
        const cell = instance.createNode({
          id,
          shape: cardShape,
          ...position,
          ...bounds,
          zIndex: 1,
        });
        const portal = document.createElement("div");
        portal.style.width = `${bounds.width}px`;
        portal.style.height = `${bounds.height}px`;
        cardHosts.set(cell, portal);
        nextPortals.set(id, portal);
        instance.addNode(cell);
      }
      for (const edge of layout.edges) {
        const visible = !hiddenEdges?.has(edge.id);
        const cell = instance.getCellById(edge.id);
        if (cell?.isEdge()) {
          if (renderedEdges.current.get(edge.id) !== edge) {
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
                strokeWidth: 1.5,
                strokeDasharray: edge.alternative ? "2 4" : null,
                targetMarker: edge.arrow
                  ? {
                      tagName: "path",
                      d: "M -5 -4 L 0 0 L -5 4",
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

    if (!initialized.current) {
      initialized.current = true;
      if (!restore.current) camera.current?.fit();
    }
  }, [hiddenEdges, layout]);

  return (
    <>
      <div className="progression-graph__viewport" ref={host}>
        <div ref={drawing} />
      </div>
      <div
        className="progression-graph__controls"
        role="group"
        aria-label="Graph controls"
      >
        <PaneIconButton
          label="Zoom In"
          icon={<Plus size={15} />}
          onClick={() => camera.current?.by(1.2)}
        />
        <PaneIconButton
          label="Zoom Out"
          icon={<Minus size={15} />}
          onClick={() => camera.current?.by(1 / 1.2)}
        />
        <PaneIconButton
          label="Fit View"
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
              selected={selected === node.id}
              onSelect={() => onSelect(node.id)}
              onFocus={(event) => {
                if (event.currentTarget.matches(":focus-visible"))
                  camera.current?.reveal(node);
              }}
            />,
            portal,
            node.id,
          )
        );
      })}
      <ul className="progression-graph__relation-text" aria-label="Graph connections">
        {layout.edges
          .filter((edge) => !hiddenEdges?.has(edge.id))
          .map((edge) => (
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
  onSelect,
  onFocus,
}: {
  node: ProgressionNode;
  selected: boolean;
  onSelect: () => void;
  onFocus: React.FocusEventHandler<HTMLButtonElement>;
}) {
  const join = data.kind === "all_of" || data.kind === "any_of";
  return (
    <button
      type="button"
      className="progression-graph__card"
      data-graph-node={id}
      data-kind={data.kind}
      aria-label={ariaLabel}
      aria-pressed={selected}
      onClick={onSelect}
      onFocus={onFocus}
    >
      <span className="progression-graph__label" title={data.label}>
        {join ? (data.kind === "all_of" ? "ALL" : "ANY") : data.label}
      </span>
      {data.level != null && (
        <span className="progression-graph__meta">Level {data.level}</span>
      )}
      {data.kind === "unresolved" && (
        <span className="progression-graph__meta">Source text</span>
      )}
    </button>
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
  const connector = { name: "rounded", args: { radius: 6 } };
  if (route && route.length >= 2) {
    const target = route[route.length - 1];
    const approach = route[route.length - 2];
    const distance = Math.hypot(approach.x - target.x, approach.y - target.y);
    const trim = edge.arrow && distance ? Math.min(arrowClearance / distance, 0.5) : 0;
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
        args: { offset: edge.arrow ? arrowClearance : 0 },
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
