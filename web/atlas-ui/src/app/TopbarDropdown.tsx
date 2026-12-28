import { Button, Dropdown, type MenuProps } from "antd";
import { ChevronDown } from "lucide-react";
import { useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { useDesktopTab } from "./DesktopTabContext";

export function useTopbarDropdown() {
  const trigger = useRef<HTMLButtonElement>(null);
  const tab = useDesktopTab();
  const activation = tab?.activation ?? 0;
  const [openedAt, setOpenedAt] = useState<number>();
  const open = tab?.active !== false && openedAt === activation;

  function closeToTrigger() {
    setOpenedAt(undefined);
    trigger.current?.focus({ preventScroll: true });
  }

  function dismissByKey(event: KeyboardEvent<HTMLElement>) {
    if (!open || (event.key !== "Escape" && event.key !== "Tab")) return;
    event.stopPropagation();
    if (event.key === "Escape") event.preventDefault();
    closeToTrigger();
  }

  return {
    trigger,
    open,
    closeToTrigger,
    dismissByKey,
    onOpenChange: (visible: boolean) => setOpenedAt(visible ? activation : undefined),
  };
}

export function TopbarDropdown({
  label,
  className,
  active,
  selectedKeys,
  items,
  triggerRef,
  open,
  onOpenChange,
  dismissByKey,
}: {
  label: string;
  className: string;
  active?: boolean;
  selectedKeys?: string[];
  items: MenuProps["items"];
  triggerRef: RefObject<HTMLButtonElement | null>;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  dismissByKey: (event: KeyboardEvent<HTMLElement>) => void;
}) {
  return (
    <Dropdown
      destroyOnHidden
      transitionName=""
      trigger={["click"]}
      placement="bottomRight"
      // eslint-disable-next-line jsx-a11y/no-autofocus -- Put focus in the menu when the user opens it.
      autoFocus
      open={open}
      onOpenChange={onOpenChange}
      menu={{
        "aria-label": label,
        items,
        selectedKeys,
        onKeyDown: dismissByKey,
      }}
    >
      <Button
        ref={triggerRef}
        className={`topbar__dropdown ${className}${active ? " topbar__current" : ""}`}
        type="text"
        aria-haspopup="menu"
        aria-expanded={open}
        data-active={active || undefined}
        onKeyDown={dismissByKey}
      >
        {label} <ChevronDown size={14} aria-hidden="true" />
      </Button>
    </Dropdown>
  );
}
