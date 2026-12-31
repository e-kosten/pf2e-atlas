import { Button, Popover } from "antd";
import { ListChecks } from "lucide-react";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useEffectEvent,
  useId,
  useMemo,
  useState,
} from "react";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { GraphActionAnchor } from "./GraphActionAnchor";
import { planRemoval } from "./progressionGraphProposal";
import type { useProgressionGraph } from "./progressionGraphSession";
import type { useGraphCanvasCommands } from "./useGraphCanvasCommands";
import "./progressionGraphRemoval.css";

type Graph = ReturnType<typeof useProgressionGraph>;
type Draft = {
  visit: Graph["visitKey"];
  model: NonNullable<Graph["frame"]>["graph"];
  selected: ReadonlySet<string>;
  anchor?: string;
  opener: HTMLElement;
};

export function useGraphRemovalMode({
  graph,
  operate,
  picker,
  cancelRemoval,
}: {
  graph: Graph;
  operate: ReturnType<typeof useGraphCanvasCommands>["operate"];
  picker: { close: () => void };
  cancelRemoval: () => void;
}) {
  const [draft, setDraft] = useState<Draft>();
  const { frame, visitKey, batchPending, staleError } = graph;
  // Retain the draft across remeasurement, orientation and fullscreen.
  // A graph edit, undo or visit change invalidates the advertised cut.
  const valid =
    draft &&
    frame &&
    draft.visit === visitKey &&
    frame.graph === draft.model &&
    frame.branch?.anchor === draft.anchor &&
    !staleError;
  if (draft && !valid) setDraft(undefined);
  const selected = valid ? draft.selected : undefined;
  const proposal = useMemo(() => {
    if (!frame || !selected?.size) return;
    const nodes = [...selected].sort();
    const id = nodes[0]!;
    return planRemoval(frame, { kind: "remove-selection", id, nodes });
  }, [frame, selected]);
  function cancel() {
    if (batchPending) return;
    setDraft(undefined);
    draft?.opener.focus({ preventScroll: true });
  }
  useEffect(() => {
    if (!valid || batchPending) return;
    function escape(event: KeyboardEvent) {
      if (
        event.defaultPrevented ||
        event.key !== "Escape" ||
        (event.target instanceof Element &&
          event.target.closest(
            ".ant-popover,.ant-dropdown,.ant-select-dropdown,[aria-expanded=true][role=combobox]",
          ))
      )
        return;
      event.preventDefault();
      event.stopPropagation();
      setDraft(undefined);
      draft?.opener.focus({ preventScroll: true });
    }
    document.addEventListener("keydown", escape);
    return () => document.removeEventListener("keydown", escape);
  }, [valid, draft, batchPending]);
  return {
    active: !!valid,
    selected,
    effects: proposal?.effects,
    pending: batchPending,
    eligible: graph.removable,
    cancel,
    start(opener: HTMLElement) {
      if (!frame || batchPending || staleError) return;
      picker.close();
      cancelRemoval();
      setDraft({
        visit: visitKey,
        model: frame.graph,
        anchor: frame.branch?.anchor,
        opener,
        selected: new Set(),
      });
    },
    check(id: string, checked: boolean) {
      if (!valid || batchPending || (frame.branch && !frame.branch.shown.items.has(id)))
        return;
      const selected = new Set(draft.selected);
      if (checked) selected.add(id);
      else selected.delete(id);
      setDraft({ ...draft, selected });
    },
    remove(trigger: HTMLElement) {
      if (proposal && !batchPending) operate(proposal, trigger);
    },
  };
}

const Removal = createContext<ReturnType<typeof useGraphRemovalMode> | null>(null);
export const GraphRemovalProvider = Removal.Provider;
export function useGraphRemoval() {
  return useContext(Removal);
}

export function GraphRemovalButton() {
  const mode = useGraphRemoval();
  if (!mode) return null;
  return (
    <PaneIconButton
      label="Select cards to remove"
      aria-pressed={mode.active}
      disabled={mode.pending}
      icon={<ListChecks size={16} aria-hidden />}
      onClick={(event) =>
        mode.active ? mode.cancel() : mode.start(event.currentTarget)
      }
    />
  );
}

export function GraphRemovalCheck({
  id,
  label,
  tabIndex,
}: {
  id: string;
  label: string;
  tabIndex: number;
}) {
  const mode = useGraphRemoval();
  if (!mode?.active || !mode.eligible(id)) return null;
  return (
    <span
      className="progression-graph__removal-check"
      onPointerDown={(event) => event.stopPropagation()}
    >
      {/* Positioned Ant checkbox glyphs paint outside SVG foreignObject in
          WebKit. Keep the check and its native hit target in one box. */}
      <input
        type="checkbox"
        tabIndex={tabIndex}
        checked={!!mode.selected?.has(id)}
        disabled={mode.pending}
        aria-label={"Select " + label + " for removal"}
        onClick={(event) => event.stopPropagation()}
        onChange={(event) => {
          // WebKit leaves pointer focus on the canvas. Resize keeps the focused card in view.
          event.currentTarget.focus({ preventScroll: true });
          mode.check(id, event.currentTarget.checked);
        }}
      />
    </span>
  );
}

function focusCancel(button: HTMLButtonElement | null) {
  button?.focus({ preventScroll: true });
}

// Ant owns the final offset and viewport adjustment. Prefer a clear spot
// around the initiating card before letting it place the popup.
function removalPlacement(trigger: HTMLElement, prompt: HTMLElement) {
  const viewport = trigger.closest(".progression-graph__viewport");
  if (!viewport) return "top";
  const anchor = trigger.getBoundingClientRect();
  const popup = prompt.closest<HTMLElement>(".ant-popover") ?? prompt;
  const width = popup.offsetWidth;
  const height = popup.offsetHeight;
  const center = (anchor.left + anchor.right - width) / 2;
  const cards = [...viewport.querySelectorAll(".progression-graph__node")]
    .filter((card) => !card.contains(trigger))
    .map((card) => card.getBoundingClientRect());
  const above = anchor.top - height;
  const below = anchor.bottom;
  const candidates = [
    ["top", center, above],
    ["bottom", center, below],
    ["topRight", anchor.right - width, above],
    ["topLeft", anchor.left, above],
    ["bottomRight", anchor.right - width, below],
    ["bottomLeft", anchor.left, below],
  ] as const;
  let best: (typeof candidates)[number][0] = "top";
  let least = Infinity;
  for (const [position, x, y] of candidates) {
    if (
      x < 0 ||
      y < 0 ||
      x + width > window.innerWidth ||
      y + height > window.innerHeight
    )
      continue;
    let covered = 0;
    for (const rect of cards) {
      const w = Math.min(rect.right, x + width) - Math.max(rect.left, x);
      const h = Math.min(rect.bottom, y + height) - Math.max(rect.top, y);
      if (w > 0 && h > 0) covered += w * h;
    }
    if (covered === 0) return position;
    if (covered < least) {
      least = covered;
      best = position;
    }
  }
  return best;
}

export function GraphRemovalConfirmation({
  confirmation,
  cancel,
}: {
  confirmation: NonNullable<ReturnType<typeof useGraphCanvasCommands>["confirmation"]>;
  cancel: () => void;
}) {
  const { trigger, effects, run } = confirmation;
  const groupSize = confirmation.group?.members.length;
  const description = useId();
  const [placement, setPlacement] =
    useState<ReturnType<typeof removalPlacement>>("top");
  const measure = useCallback(
    (prompt: HTMLDivElement | null) => {
      if (prompt) setPlacement(removalPlacement(trigger, prompt));
    },
    [trigger],
  );
  const dismiss = useEffectEvent(cancel);
  useEffect(() => {
    // Moving between graph hosts or panning the originating card out of
    // view must not leave a live confirmation without a visible anchor.
    const observer = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) dismiss();
    });
    observer.observe(trigger);
    return () => observer.disconnect();
  }, [trigger]);
  return (
    <Popover
      trigger="click"
      placement={placement}
      open
      onOpenChange={(open) => {
        if (!open) cancel();
      }}
      getPopupContainer={(button) =>
        button.closest<HTMLElement>(".ant-popover, .progression-graph__body") ??
        document.body
      }
      content={
        <div
          ref={measure}
          role="alertdialog"
          aria-label="Remove from graph"
          aria-describedby={description}
          className="progression-graph__remove-prompt"
          onKeyDownCapture={(event) => {
            if (event.key === "Escape") {
              event.stopPropagation();
              event.preventDefault();
              cancel();
            }
          }}
        >
          <div id={description}>
            {groupSize != null && (
              <strong>
                {groupSize} connections · {effects.removed.length}{" "}
                {effects.removed.length === 1 ? "card" : "cards"} removed
              </strong>
            )}
            {effects.text.map((line) => (
              <div key={line}>{line}</div>
            ))}
          </div>
          <div>
            <Button size="small" onClick={cancel} ref={focusCancel}>
              Cancel
            </Button>
            <Button danger size="small" onClick={run}>
              Remove{effects.removed.length ? " " + effects.removed.length : ""}
            </Button>
          </div>
        </div>
      }
    >
      <GraphActionAnchor anchor={trigger} />
    </Popover>
  );
}

export function GraphRemovalPanel() {
  const mode = useGraphRemoval();
  if (!mode?.active) return null;
  const { effects, selected, pending } = mode;
  const count = effects?.removed.length ?? 0;
  return (
    <div
      className="progression-graph__confirm progression-graph__removal"
      role="region"
      aria-label="Remove cards"
    >
      <div aria-live="polite" aria-atomic>
        {selected?.size ? (
          <>
            <strong>{selected.size} selected</strong>
            {effects?.text.map((line) => (
              <div key={line}>{line}</div>
            ))}
          </>
        ) : (
          "Select cards to remove. The starting card stays."
        )}
      </div>
      <Button size="small" disabled={pending} onClick={mode.cancel}>
        Cancel
      </Button>
      <Button
        size="small"
        type="primary"
        danger
        disabled={!count || pending}
        onClick={(event) => mode.remove(event.currentTarget)}
      >
        Remove{count ? " " + count : ""}
      </Button>
    </div>
  );
}
