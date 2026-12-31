import type { GraphInputMode } from "./graphInputPreference";
import type { CardSize } from "./progressionGraphLayout";

type WheelSample = Pick<
  WheelEvent,
  "deltaMode" | "deltaX" | "deltaY" | "ctrlKey" | "metaKey" | "shiftKey" | "altKey"
>;
type Action = "pan" | "zoom" | "horizontal";

export function wheelAction(
  event: WheelSample,
  dedicated: boolean,
  mode: GraphInputMode,
): Action | undefined {
  if (event.altKey) return;
  if (event.ctrlKey || event.metaKey) return "zoom";
  if (!dedicated) return;
  if (event.shiftKey) return "horizontal";
  // Pixel deltas are also emitted by high-resolution wheels. Never infer
  // device type from their speed (including a trackpad's momentum).
  const linesOrPages = event.deltaMode !== 0;
  return !event.deltaX && (mode === "mouse" || (mode === "automatic" && linesOrPages))
    ? "zoom"
    : "pan";
}

export function wheelMovement(
  event: WheelSample,
  action: Action,
  size: CardSize,
): { factor: number } | { dx: number; dy: number } {
  const unit = event.deltaMode;
  const { deltaX, deltaY } = event;
  if (action === "zoom") {
    // D3's default wheel sensitivity including the trackpad pinch multiplier.
    const rate = unit === 1 ? 0.05 : unit ? 1 : 0.002;
    return { factor: 2 ** (-deltaY * rate * (event.ctrlKey ? 10 : 1)) };
  }
  const horizontal = action === "horizontal";
  const scale = (extent: number) => (unit === 2 ? extent : unit === 1 ? 16 : 1);
  return {
    dx: -(deltaX || (horizontal ? deltaY : 0)) * scale(size.width),
    dy: horizontal ? 0 : -deltaY * scale(size.height),
  };
}

// One owner for a whole burst. A button that passes beneath the pointer
// during a pan must not send the rest of that gesture to the reader.
export function graphWheel(
  element: HTMLElement,
  input: () => { dedicated: boolean; mode: GraphInputMode },
  move: (motion: ReturnType<typeof wheelMovement>, point: [number, number]) => void,
  settle: () => void,
  signal: AbortSignal,
) {
  let burst: { action: Action; zoomModifier: boolean; shift: boolean } | undefined;
  let timer: number | undefined;
  function end() {
    window.clearTimeout(timer);
    if (!burst) return;
    burst = undefined;
    settle();
  }
  function wheel(event: WheelEvent) {
    const { dedicated, mode } = input();
    const zoomModifier = event.ctrlKey || event.metaKey;
    if (
      burst &&
      (burst.zoomModifier !== zoomModifier || burst.shift !== event.shiftKey)
    )
      end();
    if (!event.cancelable || event.defaultPrevented || event.altKey) return end();
    // The fullscreen graph is itself inside a dialog. Only controls
    // nested in this surface may opt out of a new pan.
    const control =
      event.target instanceof Element &&
      event.target.closest(
        "button:not([data-graph-node]),input,select,textarea,a,[role=dialog]",
      );
    if (
      control &&
      element.contains(control) &&
      (!burst || control.matches("[role=dialog]"))
    )
      return end();
    const action = burst?.action ?? wheelAction(event, dedicated, mode);
    if (!action) return;
    const rect = element.getBoundingClientRect();
    const motion = wheelMovement(event, action, rect);
    if ("factor" in motion ? motion.factor === 1 : !motion.dx && !motion.dy) return;
    event.preventDefault();
    event.stopPropagation();
    burst = { action, zoomModifier, shift: event.shiftKey };
    window.clearTimeout(timer);
    timer = window.setTimeout(end, 150);
    move(motion, [event.clientX - rect.left, event.clientY - rect.top]);
  }
  element.addEventListener("wheel", wheel, { passive: false, signal });
  element.addEventListener("pointerleave", end, { signal });
  element.addEventListener("pointerdown", end, { signal });
  window.addEventListener("blur", end, { signal });
  signal.addEventListener("abort", () => window.clearTimeout(timer), { once: true });
  return { end, active: () => !!burst };
}
