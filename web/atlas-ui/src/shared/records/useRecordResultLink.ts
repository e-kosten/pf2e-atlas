import { useRouter } from "@tanstack/react-router";
import {
  destinationHref,
  isPrimaryActivation,
  navigatePath,
} from "../../app/navigation";
import { recordDestination } from "../../app/destinations";
import type { KeyboardEvent, MouseEvent } from "react";

/** A native record link with Search's in-place preview and row navigation shortcuts. */
export function useRecordResultLink({
  recordKey,
  selected,
  disabled,
  href,
  previewOnEnter,
  onPreview,
}: {
  recordKey: string;
  selected: boolean;
  disabled?: boolean;
  href?: string;
  previewOnEnter?: boolean;
  onPreview: (anchor: HTMLElement) => void;
}) {
  const router = useRouter();
  const recordHref = href ?? destinationHref(recordDestination({ recordKey }), router);
  return {
    "data-record-key": recordKey,
    "aria-current": selected ? ("true" as const) : undefined,
    href: recordHref,
    onClick(event: MouseEvent<HTMLElement>) {
      if (disabled || !isPrimaryActivation(event)) return;
      event.preventDefault();
      onPreview(event.currentTarget);
    },
    onKeyDown(event: KeyboardEvent<HTMLElement>) {
      if (disabled || !isPrimaryActivation(event)) return;
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        if (previewOnEnter || event.key === " ") onPreview(event.currentTarget);
        else navigatePath(recordHref, router);
      } else if (["ArrowDown", "ArrowUp", "j", "k"].includes(event.key)) {
        event.preventDefault();
        const links = Array.from(
          event.currentTarget
            .closest('[role="list"], .reference-results')
            ?.querySelectorAll<HTMLElement>("[data-record-key]") ?? [],
        );
        const index = links.indexOf(event.currentTarget);
        const step = event.key === "ArrowDown" || event.key === "j" ? 1 : -1;
        links[Math.max(0, Math.min(links.length - 1, index + step))]?.focus();
      }
    },
  };
}
