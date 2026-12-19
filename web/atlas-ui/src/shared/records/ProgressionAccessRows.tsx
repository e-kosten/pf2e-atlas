import { Button } from "antd";
import { ChevronDown, ChevronRight } from "lucide-react";
import { useLayoutEffect, useState, type ReactNode } from "react";
import {
  accessGroups,
  accessGroupKey,
  groupLabel,
  type AccessItem,
  type AccessGroup,
} from "./progressionAccessGroups";

export type GroupState = {
  scope: string;
  expanded: readonly string[];
  setExpanded: (key: string, open: boolean) => void;
  partial: boolean;
};

// Preserve each occurrence as a keyed sibling when appending crosses a threshold.
export function ProgressionAccessRows<T>({
  items,
  describe,
  state,
  renderRow,
  renderComparison,
  rowKey,
  className,
  pages,
}: {
  items: readonly T[];
  describe: (item: T) => AccessItem;
  state?: GroupState;
  renderComparison?: (group: AccessGroup<T>, id: string) => ReactNode;
  renderRow: (item: T, onFocus: () => void, group?: AccessGroup<T>) => ReactNode;
  rowKey: (item: T) => string;
  className: string;
  pages?: string;
}) {
  const [focused, setFocused] = useState<string>();
  const groups = state ? accessGroups(items, describe) : [];
  const key = (name: string) => accessGroupKey(state?.scope, name);
  const focusedGroup =
    focused &&
    groups.find(
      (group) => group.fold && group.items.some((item) => rowKey(item) === focused),
    );
  const focusedKey = focusedGroup ? key(focusedGroup.key) : undefined;
  useLayoutEffect(() => {
    if (state && focusedKey && !state.expanded.includes(focusedKey))
      state.setExpanded(focusedKey, true);
  }, [state, focusedKey]);
  const render = (item: T, group?: AccessGroup<T>) =>
    renderRow(item, () => setFocused(rowKey(item)), group);
  return (
    <ul
      className={className}
      data-progression-pages={pages}
      data-access-grouped={!!groups.length || undefined}
      onBlurCapture={(e) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null))
          setFocused(undefined);
      }}
    >
      {!state || !groups.length
        ? items.map((item) => render(item))
        : groups.flatMap((group) => {
            const id = key(group.key);
            const open =
              !group.fold || state.expanded.includes(id) || id === focusedKey;
            const label = groupLabel(group, state.partial);
            const noted = group.ruleNotes ?? [];
            const exception =
              noted.length === 1
                ? [noted[0].label, ...noted[0].notes].join(" · ")
                : undefined;
            const heading = (
              <li
                key={id}
                className="progression-access-heading"
                data-access-fold={group.fold || undefined}
              >
                {group.fold ? (
                  <Button
                    size="small"
                    type="text"
                    aria-expanded={open}
                    onClick={() => {
                      setFocused(undefined);
                      state.setExpanded(id, !open);
                    }}
                    icon={
                      open ? (
                        <ChevronDown size={14} aria-hidden />
                      ) : (
                        <ChevronRight size={14} aria-hidden />
                      )
                    }
                  >
                    {label}
                  </Button>
                ) : (
                  <strong>{label}</strong>
                )}
                {!open && noted.length > 0 && (
                  <div className="progression-access-exceptions">
                    {exception && exception.length <= 120
                      ? exception
                      : "Rule notes for " +
                        (noted.length === 1
                          ? noted[0].label
                          : noted.length + " sources")}
                  </div>
                )}
                {!open && group.restrictions && (
                  <div className="progression-access-exceptions">
                    {[...group.restrictions].join(" · ")}
                  </div>
                )}
              </li>
            );
            if (!open) return [heading];
            // Keep partially loaded and focused rows as keyed siblings through pagination.
            if (group.dedications && !state.partial && id !== focusedKey) {
              const comparison = renderComparison?.(group, id);
              if (comparison) return [heading, comparison];
            }
            return [
              heading,
              ...(group.dedications
                ? [...group.dedications.values()].flat()
                : group.items
              ).map((item) => render(item, group)),
            ];
          })}
    </ul>
  );
}
