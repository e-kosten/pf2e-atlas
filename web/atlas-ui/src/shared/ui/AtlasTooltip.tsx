import { Tooltip, type TooltipProps } from "antd";
import {
  useCallback,
  useId,
  useImperativeHandle,
  useLayoutEffect,
  useRef,
  useState,
  type ComponentRef,
  type ElementType,
  type HTMLAttributes,
  type PointerEvent as ReactPointerEvent,
  type ReactElement,
  type Ref,
} from "react";
import { useDesktopTab } from "../../app/DesktopTabContext";

const hoverDelay = 100;
const initialAnchorTimeout = 250;
const tooltipIdPrefix = "atlas-tooltip-";

type TriggerProps = HTMLAttributes<HTMLElement> & {
  disabled?: boolean;
  ref?: Ref<HTMLElement>;
};

type AtlasTooltipProps = Omit<TriggerProps, "title"> &
  Pick<TooltipProps, "title" | "placement"> & {
    children: ReactElement<TriggerProps>;
    suspended?: boolean;
    showOnActivate?: boolean;
    suspendWhileExpanded?: boolean;
  };

type Point = Pick<PointerEvent, "clientX" | "clientY">;

function samePoint(a: Point | undefined, b: Point) {
  return a?.clientX === b.clientX && a.clientY === b.clientY;
}

function isHoverPointer(event: Pick<PointerEvent, "pointerType" | "buttons">) {
  return (
    event.pointerType === "mouse" || (event.pointerType === "pen" && !event.buttons)
  );
}

function isUsable(anchor: HTMLElement, suspendWhileExpanded: boolean) {
  return (
    anchor.isConnected &&
    anchor.ownerDocument.visibilityState !== "hidden" &&
    !anchor.closest("[hidden], [inert]") &&
    !anchor.matches(":disabled") &&
    !(suspendWhileExpanded && anchor.getAttribute("aria-expanded") === "true") &&
    (anchor.checkVisibility?.({ visibilityProperty: true }) ?? true)
  );
}

function chain<Event>(first?: (event: Event) => void, second?: (event: Event) => void) {
  if (!first || !second) return first ?? second;
  return (event: Event) => {
    first(event);
    second(event);
  };
}

function assignRef(ref: Ref<HTMLElement> | undefined, value: HTMLElement | null) {
  if (typeof ref === "function") return ref(value);
  if (ref) ref.current = value;
}

function TooltipAnchor({
  anchor,
  ref,
}: {
  anchor: HTMLElement;
  ref?: Ref<HTMLElement>;
}) {
  useImperativeHandle(ref, () => anchor, [anchor]);
  return null;
}

/** Custom popup owners can yield Escape to an Atlas tooltip in their own surface. */
export function hasActiveTooltip(scope: HTMLElement) {
  return Array.from(scope.querySelectorAll<HTMLElement>("[aria-describedby]")).some(
    (element) =>
      element
        .getAttribute("aria-describedby")
        ?.split(/\s+/)
        .some(
          (id) =>
            id.startsWith(tooltipIdPrefix) &&
            element.ownerDocument.getElementById(id)?.getAttribute("role") ===
              "tooltip",
        ),
  );
}

export function AtlasTooltip({
  children,
  title,
  placement,
  suspended = false,
  showOnActivate = false,
  suspendWhileExpanded = false,
  ref,
  ...outer
}: AtlasTooltipProps) {
  const tab = useDesktopTab();
  const activation = tab?.activation;
  const id = tooltipIdPrefix + useId();
  const child = children.props;
  const disabled = outer.disabled ?? child.disabled;
  const enabled =
    (Boolean(title) || title === 0) && !suspended && !disabled && tab?.active !== false;
  const nextSession = useRef(0);
  const [session, setSession] = useState<{
    number: number;
    anchor: HTMLElement;
    activation?: number;
    visible?: boolean;
  } | null>(null);
  const current = enabled && session?.activation === activation ? session : null;
  const anchor = current?.anchor;
  const intent = useRef({
    hovered: false,
    focused: false,
    explicit: false,
    activating: false,
    point: undefined as Point | undefined,
    dismissedAt: undefined as Point | undefined,
    cancelTimer: undefined as (() => void) | undefined,
    reentered: false,
  });
  const clearDelay = useCallback(() => {
    intent.current.cancelTimer?.();
    intent.current.cancelTimer = undefined;
  }, []);
  const dismiss = useCallback(() => {
    clearDelay();
    const state = intent.current;
    state.dismissedAt = state.point;
    state.hovered = state.focused = state.explicit = state.reentered = false;
    setSession(null);
  }, [clearDelay, setSession]);

  const reveal = useCallback(
    (number: number) => {
      const { hovered, focused, explicit } = intent.current;
      setSession((current) => {
        if (current?.number !== number) return current;
        return hovered || focused || explicit ? { ...current, visible: true } : null;
      });
    },
    [setSession],
  );

  useLayoutEffect(() => dismiss, [activation, dismiss, enabled]);

  function show(target: HTMLElement) {
    if (!enabled || !isUsable(target, suspendWhileExpanded)) return;
    const number = ++nextSession.current;
    setSession((current) =>
      current?.anchor === target && current.activation === activation
        ? current
        : { number, anchor: target, activation },
    );
  }

  function enterTrigger(event: ReactPointerEvent<HTMLElement>) {
    if (!enabled || !isHoverPointer(event)) return;
    const state = intent.current;
    const { clientX, clientY } = event;
    state.point = { clientX, clientY };
    if (samePoint(state.dismissedAt, event)) {
      state.reentered = true;
      return;
    }
    state.dismissedAt = undefined;
    state.reentered = false;
    state.hovered = true;
    clearDelay();
    const target = event.currentTarget;
    if (anchor === target) return;
    const owner = target.ownerDocument;
    function cancelOnEscape(event: KeyboardEvent) {
      if (event.key === "Escape") dismiss();
    }
    const timer = setTimeout(() => {
      clearDelay();
      show(target);
    }, hoverDelay);
    function cancelOnHide() {
      if (owner.visibilityState === "hidden") dismiss();
    }
    owner.addEventListener("keydown", cancelOnEscape, true);
    owner.addEventListener("visibilitychange", cancelOnHide);
    owner.defaultView?.addEventListener("blur", dismiss);
    state.cancelTimer = () => {
      clearTimeout(timer);
      owner.removeEventListener("keydown", cancelOnEscape, true);
      owner.removeEventListener("visibilitychange", cancelOnHide);
      owner.defaultView?.removeEventListener("blur", dismiss);
    };
  }

  const leave = useCallback(() => {
    clearDelay();
    const state = intent.current;
    state.hovered = false;
    if (!state.focused && !state.explicit) {
      const timer = setTimeout(() => setSession(null), hoverDelay);
      state.cancelTimer = () => clearTimeout(timer);
    }
  }, [clearDelay, setSession]);

  const enterPopup = useCallback(
    (event: PointerEvent) => {
      if (!isHoverPointer(event)) return;
      intent.current.hovered = true;
      clearDelay();
    },
    [clearDelay],
  );

  const childRef = child.ref;
  const forwardRefs = useCallback(
    (node: HTMLElement | null) => {
      const childCleanup = assignRef(childRef, node);
      const outerCleanup = childRef === ref ? undefined : assignRef(ref, node);
      if (!node) return;
      return () => {
        if (childCleanup) childCleanup();
        else assignRef(childRef, null);
        if (childRef === ref) return;
        if (outerCleanup) outerCleanup();
        else assignRef(ref, null);
      };
    },
    [childRef, ref],
  );

  const descriptions = [
    ...new Set(
      [child["aria-describedby"], outer["aria-describedby"], current?.visible && id]
        .flatMap((description) => (description ? description.split(/\s+/) : []))
        .filter(Boolean),
    ),
  ].join(" ");

  const Trigger = children.type as ElementType<TriggerProps>;
  const triggerProps: TriggerProps = {
    ...child,
    ...outer,
    ref: forwardRefs,
    className:
      [child.className, outer.className].filter(Boolean).join(" ") || undefined,
    disabled,
    "aria-describedby": descriptions || undefined,
    onMouseEnter: chain(child.onMouseEnter, outer.onMouseEnter),
    onMouseLeave: chain(child.onMouseLeave, outer.onMouseLeave),
    onMouseDown: chain(child.onMouseDown, outer.onMouseDown),
    onTouchStart: chain(child.onTouchStart, outer.onTouchStart),
    onContextMenu: chain(child.onContextMenu, outer.onContextMenu),
    onKeyDown: chain(child.onKeyDown, outer.onKeyDown),
    onPointerEnter(event) {
      enterTrigger(event);
      child.onPointerEnter?.(event);
      outer.onPointerEnter?.(event);
    },
    onPointerMove(event) {
      const state = intent.current;
      if (isHoverPointer(event) && !samePoint(state.point, event)) {
        if (state.reentered) enterTrigger(event);
        else state.point = { clientX: event.clientX, clientY: event.clientY };
      }
      child.onPointerMove?.(event);
      outer.onPointerMove?.(event);
    },
    onPointerLeave(event) {
      if (isHoverPointer(event)) {
        const state = intent.current;
        if (!samePoint(state.dismissedAt, event)) state.dismissedAt = undefined;
        state.reentered = false;
        leave();
      }
      child.onPointerLeave?.(event);
      outer.onPointerLeave?.(event);
    },
    onPointerDown(event) {
      dismiss();
      child.onPointerDown?.(event);
      outer.onPointerDown?.(event);
    },
    onFocus(event) {
      if (!intent.current.activating && event.currentTarget.matches(":focus-visible")) {
        intent.current.focused = true;
        clearDelay();
        show(event.currentTarget);
      }
      child.onFocus?.(event);
      outer.onFocus?.(event);
    },
    onBlur(event) {
      const state = intent.current;
      state.focused = state.explicit = false;
      if (!state.hovered) {
        clearDelay();
        setSession(null);
      }
      child.onBlur?.(event);
      outer.onBlur?.(event);
    },
    onClick(event) {
      dismiss();
      const state = intent.current;
      state.activating = true;
      try {
        child.onClick?.(event);
        outer.onClick?.(event);
        if (showOnActivate && !event.defaultPrevented && enabled) {
          event.currentTarget.focus({ preventScroll: true });
          state.explicit = true;
          show(event.currentTarget);
        }
      } finally {
        state.activating = false;
      }
    },
  };
  return (
    <>
      <Trigger key={children.key} {...triggerProps} />
      {current && (
        <TooltipPopup
          key={current.number}
          sessionNumber={current.number}
          anchor={current.anchor}
          id={id}
          visible={!!current.visible}
          reveal={reveal}
          title={title}
          placement={placement}
          suspendWhileExpanded={suspendWhileExpanded}
          dismiss={dismiss}
          enter={enterPopup}
          leave={leave}
        />
      )}
    </>
  );
}

type PopupProps = Pick<TooltipProps, "title" | "placement"> & {
  anchor: HTMLElement;
  id: string;
  visible: boolean;
  sessionNumber: number;
  reveal: (number: number) => void;
  suspendWhileExpanded: boolean;
  dismiss: () => void;
  enter: (event: PointerEvent) => void;
  leave: () => void;
};

function TooltipPopup({
  anchor,
  id,
  visible,
  sessionNumber,
  reveal,
  suspendWhileExpanded,
  dismiss,
  enter,
  leave,
  ...tooltip
}: PopupProps) {
  const tooltipRef = useRef<ComponentRef<typeof Tooltip>>(null);
  const popupRef = useRef<HTMLElement | null>(null);

  const onPopupAlign = useCallback(
    (popup: HTMLElement) => {
      if (popupRef.current === popup) return;
      popupRef.current?.removeEventListener("pointerenter", enter);
      popupRef.current?.removeEventListener("pointerleave", leave);
      popupRef.current = popup;
      popup.addEventListener("pointerenter", enter);
      popup.addEventListener("pointerleave", leave);
    },
    [enter, leave],
  );

  useLayoutEffect(() => {
    if (visible) return;
    const owner = anchor.ownerDocument;
    const cancelPendingEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape") dismiss();
    };
    owner.addEventListener("keydown", cancelPendingEscape, true);
    return () => owner.removeEventListener("keydown", cancelPendingEscape, true);
  }, [anchor, dismiss, visible]);

  useLayoutEffect(() => {
    const owner = anchor.ownerDocument;
    const window = owner.defaultView;
    if (!window) return;
    let frame = 0;
    let anchored = false;
    let disposed = false;
    let clippedBounds: DOMRectReadOnly | undefined;
    const initialAnchorDeadline = window.setTimeout(dismiss, initialAnchorTimeout);
    let previousBounds: number[] | undefined;
    const sync = () => {
      if (!isUsable(anchor, suspendWhileExpanded)) {
        dismiss();
        return;
      }
      const { x, y, width, height } = anchor.getBoundingClientRect();
      if (
        clippedBounds &&
        (x !== clippedBounds.x ||
          y !== clippedBounds.y ||
          width !== clippedBounds.width ||
          height !== clippedBounds.height)
      ) {
        // An edge-touching zero-size target can already report a ratio of one.
        // Ask for a fresh intersection when the initial layout gives it a size.
        clippedBounds = undefined;
        observer.unobserve(anchor);
        observer.observe(anchor);
      }
      const scope = popupRef.current?.offsetParent?.getBoundingClientRect();
      const visual = window.visualViewport;
      const bounds = [
        x,
        y,
        width,
        height,
        scope?.x ?? 0,
        scope?.y ?? 0,
        scope?.width ?? 0,
        scope?.height ?? 0,
        visual?.offsetLeft ?? 0,
        visual?.offsetTop ?? 0,
        visual?.width ?? window.innerWidth,
        visual?.height ?? window.innerHeight,
      ];
      if (
        previousBounds &&
        bounds.some((value, index) => value !== previousBounds?.[index])
      ) {
        tooltipRef.current?.forceAlign();
      }
      previousBounds = bounds;
      frame = window.requestAnimationFrame(sync);
    };
    const observer = new IntersectionObserver(
      (entries) => {
        const entry = entries[entries.length - 1];
        if (disposed || !entry) return;
        if (!entry.intersectionRect.width || !entry.intersectionRect.height) {
          if (anchored) dismiss();
          else clippedBounds = entry.boundingClientRect;
          return;
        }
        if (anchored) return;
        // A popup owner can focus an action while it is still measuring layout.
        // Wait for an actual intersection before displaying or registering Escape.
        anchored = true;
        clippedBounds = undefined;
        window.clearTimeout(initialAnchorDeadline);
        reveal(sessionNumber);
      },
      { threshold: [0, Number.EPSILON] },
    );
    observer.observe(anchor);
    frame = window.requestAnimationFrame(sync);

    const dismissOutside = (event: PointerEvent) => {
      if (
        !event.composedPath().includes(anchor) &&
        !(popupRef.current && event.composedPath().includes(popupRef.current))
      )
        dismiss();
    };
    const onVisibilityChange = () => {
      if (owner.visibilityState === "hidden") dismiss();
    };
    owner.addEventListener("pointerdown", dismissOutside, true);
    owner.addEventListener("visibilitychange", onVisibilityChange);
    window.addEventListener("blur", dismiss);
    return () => {
      disposed = true;
      observer.disconnect();
      window.clearTimeout(initialAnchorDeadline);
      window.cancelAnimationFrame(frame);
      owner.removeEventListener("pointerdown", dismissOutside, true);
      owner.removeEventListener("visibilitychange", onVisibilityChange);
      window.removeEventListener("blur", dismiss);
      popupRef.current?.removeEventListener("pointerenter", enter);
      popupRef.current?.removeEventListener("pointerleave", leave);
      popupRef.current = null;
    };
  }, [anchor, dismiss, enter, leave, reveal, sessionNumber, suspendWhileExpanded]);

  if (!visible) return null;
  return (
    // Ant keeps a closing popup on its Escape stack until motion finishes. Keeping
    // the real trigger outside this layer lets dismissal remove only the popup.
    <Tooltip
      {...tooltip}
      ref={tooltipRef}
      id={id}
      open
      trigger={[]}
      unique={false}
      motion={{ motionName: "" }}
      onPopupAlign={onPopupAlign}
      onOpenChange={(open) => {
        if (!open) dismiss();
      }}
    >
      <TooltipAnchor anchor={anchor} />
    </Tooltip>
  );
}
