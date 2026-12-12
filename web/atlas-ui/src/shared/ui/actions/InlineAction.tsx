import { Button } from "antd";
import { AtlasTooltip } from "../AtlasTooltip";
import type { ComponentPropsWithRef, ReactNode } from "react";
import "../../../styles/ui/inline-action.css";

type InlineActionProps = Omit<
  ComponentPropsWithRef<typeof Button>,
  "aria-label" | "children" | "icon" | "type" | "size"
> & {
  label: string;
  icon: ReactNode;
  tooltip?: boolean;
};

function InlineAction({
  label,
  icon,
  tooltip = true,
  title,
  className,
  onClick,
  ...buttonProps
}: InlineActionProps) {
  const action = (
    <Button
      {...buttonProps}
      className={["inline-icon-action", className].filter(Boolean).join(" ")}
      type="text"
      aria-label={label}
      icon={icon}
      title={tooltip ? undefined : title}
      onClick={onClick}
    />
  );
  return (
    <AtlasTooltip
      title={tooltip ? (title ?? label) : undefined}
      showOnActivate={!onClick && buttonProps.href === undefined}
    >
      {action}
    </AtlasTooltip>
  );
}

/** Ant's native control and overlay events pass through; this owner supplies inline geometry. */
export function InlineIconButton(props: Omit<InlineActionProps, "href">) {
  return <InlineAction {...props} />;
}
export function InlineIconLink(props: InlineActionProps & { href: string }) {
  return <InlineAction {...props} />;
}

/** Attach annotations to the final literal fragment without duplicating linked elements. */
export function InlineContext({
  children,
  actions,
}: {
  children: ReactNode;
  actions: ReactNode;
}) {
  if (!actions) return children;
  if (typeof children === "string") {
    const match = /^(.*\s)?(\S+\s*)$/su.exec(children);
    const leading = match?.[1] ?? "";
    const trailing = match?.[2] ?? children;
    return (
      <>
        {leading}
        <span className="inline-context-tail">
          <span className="inline-context-content">{trailing}</span>
          <span className="inline-context-actions">{actions}</span>
        </span>
      </>
    );
  }
  return (
    <span className="inline-context-tail inline-context-tail--rich">
      <span className="inline-context-content">{children}</span>
      <span className="inline-context-actions">{actions}</span>
    </span>
  );
}

const attachments = new WeakMap<Element, { target: HTMLElement; group: HTMLElement }>();

function restoreMovedFocus(owner: Document, focused: Element | null) {
  if (
    owner.activeElement === owner.body &&
    focused instanceof HTMLElement &&
    focused.isConnected
  ) {
    focused.focus({ preventScroll: true });
  }
}

/** Attach a portal to authored DOM using the same layout as InlineContext. */
export function attachInlineAction(target: HTMLElement, host: HTMLElement) {
  const doc = target.ownerDocument;
  const focused = doc.activeElement;
  const existing = target.parentElement?.nextElementSibling;
  if (existing && attachments.get(existing)?.target === target) {
    if (host.parentElement !== existing) {
      detachInlineAction(host);
      existing.append(host);
      restoreMovedFocus(doc, focused);
    }
    return;
  }

  detachInlineAction(host);
  const group = doc.createElement("span");
  const content = doc.createElement("span");
  const actions = doc.createElement("span");
  group.className = "inline-context-tail inline-context-tail--rich";
  content.className = "inline-context-content";
  actions.className = "inline-context-actions";
  attachments.set(actions, { target, group });
  target.before(group);
  group.append(content, actions);
  content.append(target);
  actions.append(host);
  restoreMovedFocus(doc, focused);
}

export function detachInlineAction(host: HTMLElement) {
  const actions = host.parentElement;
  const attachment = actions && attachments.get(actions);
  host.remove();
  if (!actions || !attachment || actions.childElementCount) return;

  attachments.delete(actions);
  const { target, group } = attachment;
  const doc = target.ownerDocument;
  const focused = doc.activeElement;
  group.replaceWith(target);
  restoreMovedFocus(doc, focused);
}
