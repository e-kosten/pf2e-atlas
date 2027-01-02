import { Button, Space } from "antd";
import { useBlocker, useRouter } from "@tanstack/react-router";
import { useLayoutEffect, useRef } from "react";
import type { DesktopTabRuntime } from "../../app/DesktopTabContext";
import { AtlasModal } from "../../shared/ui/overlays/AtlasModal";

export function useDraftNavigation(
  dirty: () => boolean,
  pending: () => Promise<unknown> | null,
  windowsTab?: DesktopTabRuntime | null,
) {
  const { history } = useRouter();
  const origin = useRef<{
    activation: number;
    location: typeof history.location;
  } | null>(null);
  const waiting = useRef(0);
  const blocker = useBlocker({
    withResolver: true,
    shouldBlockFn: async ({ current, next, action }) => {
      if (current.pathname === next.pathname) return false;
      if (windowsTab && action !== "PUSH" && action !== "REPLACE") {
        origin.current = {
          activation: windowsTab.activation,
          location: history.location,
        };
      }
      const write = pending();
      if (write) {
        waiting.current += 1;
        try {
          await write;
        } finally {
          waiting.current -= 1;
        }
      }
      return dirty();
    },
    enableBeforeUnload: () => Boolean(pending()) || dirty(),
  });
  // A tab may have been suspended even before a failed save opens the prompt.
  // Settle the resolver so a stale request cannot hold up the next traversal.
  useLayoutEffect(() => {
    if (
      blocker.status !== "blocked" ||
      blocker.action === "PUSH" ||
      blocker.action === "REPLACE"
    )
      return;
    const from = origin.current;
    if (!from) return;
    if (
      !windowsTab?.active ||
      windowsTab.activation !== from.activation ||
      history.location !== from.location
    ) {
      blocker.reset();
      return;
    }
    return history.subscribe(() => blocker.reset());
  }, [blocker, history, windowsTab]);
  return { blocker, waiting };
}

export function DraftDiscardDialog({
  open,
  title,
  description,
  onKeep,
  onDiscard,
}: {
  open: boolean;
  title: string;
  description: string;
  onKeep: () => void;
  onDiscard: () => void;
}) {
  const keepEditing = useRef<HTMLButtonElement>(null);
  return (
    <AtlasModal
      open={open}
      layout="confirmation"
      title={title}
      width={416}
      closable={false}
      onCancel={onKeep}
      afterOpenChange={(visible) => {
        if (visible) keepEditing.current?.focus({ preventScroll: true });
      }}
      footer={
        <Space>
          <Button ref={keepEditing} onClick={onKeep}>
            Keep editing
          </Button>
          <Button type="primary" danger onClick={onDiscard}>
            Discard
          </Button>
        </Space>
      }
    >
      {description}
    </AtlasModal>
  );
}
