import { EdgeView, type Graph } from "@antv/x6";
import { select } from "d3-selection";
import { zoom, zoomIdentity, zoomTransform, type ZoomTransform } from "d3-zoom";
import type { KeyboardEvent } from "react";
import type { GraphViewport, PaintedGraph } from "./progressionGraphCamera";
import type { GraphLayout } from "./progressionGraphLayout";

export const zoomBounds: [number, number] = [0.23, 1.5];
export const mouseConnectorRadius = 8;
const touchConnectorRadius = 14;
const gestureSlop = 5;

// A press belongs to one painted graph. Never activate it after a redraw.
export function attachGraphGestures({
  element,
  instance,
  drawing: readDrawing,
  registerInput,
  selectConnector,
  reportCamera,
}: {
  element: HTMLDivElement;
  instance: Graph;
  drawing: () => PaintedGraph | null;
  registerInput: () => void;
  selectConnector: (id?: string, point?: CanvasPoint) => void;
  reportCamera: (settled: boolean, transform?: ZoomTransform) => void;
}) {
  const surface = select(element);
  let mousePress: CanvasPress | undefined;
  let touchPress: CanvasPress | undefined;
  const touchPointers = new Set<number>();
  let blankRelease: CanvasRelease | undefined;
  let doubleZoom: CanvasRelease | undefined;
  let handledRelease: CanvasRelease | undefined;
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
          release.drawing === readDrawing() &&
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
      if (instance.scale().sx !== transform.k) instance.scale(transform.k, transform.k);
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
  element.addEventListener("mousedown", preventCanvasMouseDown, options);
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

    const drawing = readDrawing();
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
    if (event.button || event.ctrlKey) return;
    // A large stack can fill the viewport. Leave native clicks on the
    // original button, but let a drag pan from a name or a gap in the grid.
    const control = target instanceof Element && target.closest("button, input");
    if (
      card &&
      (!(target instanceof Element) ||
        !target.closest(".progression-graph__choices") ||
        (control && !control.hasAttribute("data-graph-node")))
    )
      return;
    (control || element).setPointerCapture(event.pointerId);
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

  function preventCanvasMouseDown(event: MouseEvent) {
    // Cancelling pointerdown suppresses the mousedown Ant uses to dismiss
    // popovers. Prevent native selection and focus changes here instead.
    if (
      (mousePress && !buttonAtEvent(event)) ||
      (handledRelease?.pointerType === "touch" &&
        event.timeStamp - handledRelease.time <= 750)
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
      press.drawing === readDrawing() &&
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
      selectConnector(press.connector, release);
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
      if (!modified(event)) selectConnector(undefined);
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

  return {
    move,
    restore,
    by: (factor: number) => surface.call(gestures.scaleBy, factor),
    detach() {
      listeners.abort();
      delete element.dataset.panning;
      surface.on(".zoom", null);
      gestures.on(".atlas", null);
    },
  };
}

export function moveConnectionFocus(
  event: KeyboardEvent<HTMLButtonElement>,
  id: string,
  connections: GraphLayout["edges"],
  instance: Graph | null,
  list: HTMLUListElement | null,
  skipReveal: { current: boolean },
) {
  const key = event.key;
  const backwards = key === "ArrowUp" || key === "ArrowLeft";
  const forwards = key === "ArrowDown" || key === "ArrowRight";
  if (!backwards && !forwards && key !== "Home" && key !== "End") return;
  event.preventDefault();
  const edges = connections.filter((edge) =>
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
  if (next) focusConnectionButton(list, next.id, skipReveal);
}

export function focusConnectionButton(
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

export function edgeView(graph: Graph, id: string) {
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
