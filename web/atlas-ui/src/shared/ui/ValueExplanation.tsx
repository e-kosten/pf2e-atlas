import { Button, Popover, theme, Tooltip } from "antd";
import { Info, X } from "lucide-react";
import {
  useEffect,
  useEffectEvent,
  useId,
  useImperativeHandle,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
  type Ref,
} from "react";
import { InlineIconButton } from "./actions/InlineAction";
import { restoreOverlayFocus } from "./overlays/restoreOverlayFocus";

export type ValueExplanationHandle = {
  openAt: (targetId: string) => void;
};

/** An explanation of readable content; children must not contain other controls. */
export function ValueExplanation({
  children,
  label,
  content,
  title,
  iconOnly = false,
  ref,
}: {
  children: ReactNode;
  label: string;
  content: ReactNode;
  title?: ReactNode;
  iconOnly?: boolean;
  ref?: Ref<ValueExplanationHandle>;
}) {
  const { token } = theme.useToken();
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const popup = useRef<HTMLDivElement>(null);
  const popupId = useId();
  const focusAtOpen = useRef<Element | null>(null);
  const requestedTarget = useRef<string>(undefined);
  const focusRequestedTarget = () => {
    const id = requestedTarget.current;
    const destination = id && popup.current?.ownerDocument.getElementById(id);
    if (!destination || !popup.current?.contains(destination)) return false;
    requestedTarget.current = undefined;
    destination.focus();
    return true;
  };
  useImperativeHandle(ref, () => ({
    openAt(targetId) {
      requestedTarget.current = targetId;
      if (!open || !focusRequestedTarget()) {
        focusAtOpen.current = trigger.current?.ownerDocument.activeElement ?? null;
        setOpen(true);
      }
    },
  }));
  const close = () => {
    requestedTarget.current = undefined;
    restoreOverlayFocus(trigger.current, popup.current);
    setOpen(false);
  };
  const dismissOffscreen = useEffectEvent(close);
  useEffect(() => {
    if (!open || !trigger.current) return;
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) dismissOffscreen();
    });
    observer.observe(trigger.current);
    return () => observer.disconnect();
  }, [open]);
  const dismissEscape = (event: React.KeyboardEvent) => {
    if (event.key !== "Escape" || !open) return;
    event.preventDefault();
    event.stopPropagation();
    close();
  };
  const triggerProps = {
    ref: trigger,
    "aria-haspopup": "dialog",
    "aria-expanded": open,
    "aria-controls": open ? popupId : undefined,
    onKeyDown: dismissEscape,
  } as const;
  return (
    <Popover
      open={open}
      trigger="click"
      fresh
      destroyOnHidden
      onOpenChange={(next) => {
        if (next) {
          focusAtOpen.current = trigger.current?.ownerDocument.activeElement ?? null;
          setOpen(true);
        } else close();
      }}
      afterOpenChange={(next) => {
        // WebKit may leave focus on the previous control after a pointer click.
        // Respect any deliberate focus move made while the opening motion runs.
        if (next && open && document.activeElement === focusAtOpen.current) {
          if (!focusRequestedTarget()) popup.current?.focus({ preventScroll: true });
        }
      }}
      content={
        // eslint-disable-next-line jsx-a11y/no-noninteractive-element-interactions -- The focusable nonmodal dialog consumes Escape before its surrounding Drawer.
        <div
          ref={popup}
          id={popupId}
          className="value-explanation"
          role="dialog"
          aria-label={label}
          tabIndex={-1}
          onKeyDown={dismissEscape}
        >
          <div className="value-explanation__header">
            {title && <strong className="value-explanation__title">{title}</strong>}
            <Tooltip title="Close explanation" trigger={["hover", "focus"]}>
              <Button
                type="text"
                size="small"
                aria-label="Close explanation"
                icon={<X size={14} aria-hidden="true" />}
                onClick={close}
              />
            </Tooltip>
          </div>
          {content}
        </div>
      }
    >
      {iconOnly ? (
        <InlineIconButton
          {...triggerProps}
          icon={<Info aria-hidden="true" />}
          label={label}
          title={label}
          tooltip={false}
        />
      ) : (
        <Button
          {...triggerProps}
          type="text"
          size="small"
          className="explained-value"
          aria-labelledby={`${popupId}-context ${popupId}-value`}
          style={{ "--explanation-hover": token.colorLinkHover } as CSSProperties}
          styles={{
            root: {
              display: "inline",
              height: "auto",
              maxWidth: "100%",
              padding: 0,
              borderWidth: 0,
              color: "inherit",
              background: "transparent",
              font: "inherit",
              whiteSpace: "normal",
              textAlign: "start",
            },
          }}
        >
          <span id={`${popupId}-context`} className="sr-only">
            {label}:
          </span>
          <span id={`${popupId}-value`} className="explained-value__label">
            {children}
          </span>
        </Button>
      )}
    </Popover>
  );
}
