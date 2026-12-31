import {
  useEffectEvent,
  useImperativeHandle,
  useLayoutEffect,
  useMemo,
  useRef,
  type PointerEvent,
  type Ref,
} from "react";
import { displayedCard } from "./progressionGraphDisplay";
import type { GraphViewport } from "./progressionGraphCamera";
import { mapProjection, nodeCenter, samePosition } from "./progressionGraphNavigation";
import type {
  Box,
  CardSize,
  GraphLayout,
  GraphPoint,
  ProgressionEdge,
} from "./progressionGraphLayout";

const size = { width: 180, height: 118 };
export type MapIndicator = { update: (view: GraphViewport, size: CardSize) => void };
type Drag = {
  id: number;
  start: GraphViewport;
  offset?: GraphPoint;
  layout: GraphLayout;
  width: number;
  height: number;
};

export function GraphMinimap({
  layout,
  selected,
  connector,
  bounds,
  ref,
  read,
  move,
  commit,
  settle,
}: {
  layout: GraphLayout;
  selected: string;
  connector?: ProgressionEdge;
  bounds: Box;
  ref: Ref<MapIndicator>;
  read: () =>
    { center: GraphViewport; viewport: GraphViewport; size: CardSize } | undefined;
  move: (center: GraphViewport, live: boolean) => void;
  commit: (start: GraphViewport) => void;
  settle: () => void;
}) {
  const map = useMemo(() => mapProjection(bounds, size), [bounds]);
  const svg = useRef<SVGSVGElement>(null);
  const indicator = useRef<SVGRectElement>(null);
  const drag = useRef<Drag>(undefined);
  function cancel() {
    const active = drag.current;
    if (!active) return;
    drag.current = undefined;
    if (svg.current?.hasPointerCapture(active.id))
      svg.current.releasePointerCapture(active.id);
    if (active.offset) settle();
  }
  function update(view: GraphViewport, viewport: CardSize) {
    const active = drag.current;
    if (
      active &&
      (viewport.width !== active.width || viewport.height !== active.height)
    )
      cancel();
    const box = map.window(view, viewport);
    for (const [key, value] of Object.entries(box))
      indicator.current?.setAttribute(key, String(value));
  }
  useImperativeHandle(ref, () => ({ update }));
  useLayoutEffect(() => {
    const view = read();
    if (view) update(view.viewport, view.size);
  });
  const interrupt = useEffectEvent(cancel);
  useLayoutEffect(() => {
    window.addEventListener("blur", interrupt);
    return () => {
      window.removeEventListener("blur", interrupt);
      interrupt();
    };
  }, [layout]);

  function world(event: PointerEvent<SVGSVGElement>) {
    const rect = event.currentTarget.getBoundingClientRect();
    return map.world({
      x: ((event.clientX - rect.left) * size.width) / rect.width,
      y: ((event.clientY - rect.top) * size.height) / rect.height,
    });
  }
  function position(event: PointerEvent<SVGSVGElement>, end: boolean) {
    const active = drag.current;
    if (!active || active.id !== event.pointerId) return;
    const view = read();
    if (
      !view ||
      layout !== active.layout ||
      view.size.width !== active.width ||
      view.size.height !== active.height
    ) {
      cancel();
      return;
    }
    if (!active.offset && !end) return;
    const point = world(event);
    // A drag can leave the SVG, and a tall diagram has wide empty margins.
    // Never lose the drawing entirely when the pointer crosses either edge.
    const clamp = (value: number, origin: number, length: number, start: number) =>
      Math.max(
        Math.min(origin, start),
        Math.min(Math.max(origin + length, start), value),
      );
    const next = {
      x: clamp(
        point.x - (active.offset?.x ?? 0),
        bounds.x,
        bounds.width,
        active.offset ? active.start.x : bounds.x,
      ),
      y: clamp(
        point.y - (active.offset?.y ?? 0),
        bounds.y,
        bounds.height,
        active.offset ? active.start.y : bounds.y,
      ),
      zoom: active.start.zoom,
    };
    if (end) drag.current = undefined;
    move(next, !end);
    if (end && !samePosition(active.start, next)) commit(active.start);
  }
  const card = displayedCard(layout, selected);
  return (
    <svg
      className="progression-map"
      viewBox="0 0 180 118"
      ref={svg}
      role="group"
      aria-label="Graph minimap"
      aria-keyshortcuts="ArrowLeft ArrowRight ArrowUp ArrowDown"
      tabIndex={0}
      onPointerDown={(event) => {
        if (event.button || !event.isPrimary || drag.current) return;
        const view = read();
        if (!view) return;
        const point = world(event);
        const offset =
          event.target === indicator.current
            ? { x: point.x - view.center.x, y: point.y - view.center.y }
            : undefined;
        drag.current = {
          id: event.pointerId,
          start: view.center,
          layout,
          offset,
          ...view.size,
        };
        event.currentTarget.setPointerCapture(event.pointerId);
        event.currentTarget.focus({ preventScroll: true });
      }}
      onPointerMove={(e) => position(e, false)}
      onPointerUp={(e) => position(e, true)}
      onPointerCancel={cancel}
      onLostPointerCapture={cancel}
      onKeyDown={(e) => {
        if (e.ctrlKey || e.metaKey || e.altKey || e.shiftKey) return;
        const x = Number(e.key === "ArrowRight") - Number(e.key === "ArrowLeft");
        const y = Number(e.key === "ArrowDown") - Number(e.key === "ArrowUp");
        const view = read();
        if (!(x || y) || !view) return;
        e.preventDefault();
        const { center, size } = view;
        move(
          {
            x: center.x + (x * size.width) / (2 * center.zoom),
            y: center.y + (y * size.height) / (2 * center.zoom),
            zoom: center.zoom,
          },
          false,
        );
        commit(center);
      }}
    >
      <g
        transform={`translate(${map.x} ${map.y}) scale(${map.scale})`}
        pointerEvents="none"
      >
        {layout.edges.map((edge) => {
          const p = edge.data?.route;
          return (
            p && (
              <polyline
                key={edge.id}
                points={p.map(({ x, y }) => x + "," + y).join(" ")}
                fill="none"
                stroke={
                  edge.id === connector?.id ? "var(--selection-border)" : "var(--muted)"
                }
                strokeOpacity={edge.id === connector?.id ? 1 : 0.55}
                vectorEffect="non-scaling-stroke"
              />
            )
          );
        })}
        {layout.nodes.map(({ id, position, size, data }) => (
          <rect
            key={id}
            {...position}
            width={size.width}
            height={size.height}
            rx={Math.min(7, size.height / 4)}
            fill="var(--muted)"
            fillOpacity={data.kind === "group" ? 0.18 : 0.65}
            stroke="var(--muted)"
            strokeWidth={0.7}
            vectorEffect="non-scaling-stroke"
          />
        ))}
        {layout.nodes.map(
          ({ id, position, size }) =>
            size.memberBoxes && (
              <g
                key={id}
                transform={`translate(${position.x} ${position.y})`}
                fill="var(--muted)"
                fillOpacity={0.52}
              >
                {[...size.memberBoxes].map(([member, box]) => (
                  <rect key={member} {...box} rx={3} />
                ))}
              </g>
            ),
        )}
        {card && !connector && (
          <circle
            cx={nodeCenter(card).x}
            cy={nodeCenter(card).y}
            r={3.6 / map.scale}
            fill="var(--selection-border)"
            stroke="var(--panel)"
            strokeWidth={1 / map.scale}
          />
        )}
      </g>
      <rect ref={indicator} className="progression-map__window" rx={2} />
    </svg>
  );
}
