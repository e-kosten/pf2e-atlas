import { useEffect, useRef, useState, type RefObject } from "react";
import {
  planRemoval,
  matchesGroup,
  expansionDirection,
  type GraphEdit,
  type RemovalPlan,
} from "./progressionGraphProposal";
import { editableUses } from "./progressionGraphBranch";
import { cardIdForControl } from "./progressionGraphCards";
import { displayedCard } from "./progressionGraphDisplay";
import { restoreGraphCardFocus } from "./ProgressionGraphCanvas";
import type { ListTarget } from "./ProgressionListLayout";
import type { useProgressionGraph } from "./progressionGraphSession";
import type { GraphFrame } from "./progressionGraphTransition";
import type { ExpansionFraming } from "./progressionGraphCamera";
import { accessSection } from "./progressionSections";

type GraphSession = ReturnType<typeof useProgressionGraph>;

// Snapshot the focused control before the session replaces nodes, then restore
// focus only if the control disappeared and the reader has not moved elsewhere.
export function useGraphCanvasCommands({
  graph,
  onPickerAdd,
  activeBody,
  inspectorHeading,
  fullscreenActive,
  fullscreen,
  pendingTarget,
}: {
  graph: GraphSession;
  onPickerAdd: (version: symbol, feedback: string) => void;
  activeBody: RefObject<HTMLDivElement | null>;
  inspectorHeading: RefObject<HTMLHeadingElement | null>;
  fullscreenActive: RefObject<boolean>;
  fullscreen: boolean;
  pendingTarget: RefObject<
    (ListTarget & { subject?: string; keepCardFocus?: boolean }) | undefined
  >;
}) {
  const { frame } = graph;
  const cameraIntent = useRef(0);
  const pendingExpansion = useRef<(ExpansionFraming & { version: symbol }) | undefined>(
    undefined,
  );
  const [expansionOverflow, setExpansionOverflow] = useState(false);
  const [notice, setNotice] = useState<{ version: symbol; text: string }>();
  useEffect(() => {
    if (!notice) return;
    const timeout = setTimeout(() => setNotice(undefined), 4000);
    return () => clearTimeout(timeout);
  }, [notice]);
  const focusBeforeChange = useRef<{
    element: HTMLElement;
    card?: string;
    picker?: string;
    removalIntent?: number;
  }>(null);

  useEffect(() => {
    const focus = focusBeforeChange.current;
    if (!focus) return;
    const active = document.activeElement;
    if (active !== focus.element && active !== document.body) {
      focusBeforeChange.current = null;
      return;
    }
    if (focus.element.isConnected && !focus.picker) return;
    focusBeforeChange.current = null;
    const body = activeBody.current;
    if (
      focus.picker &&
      body?.querySelector(`[data-picker="${CSS.escape(focus.picker)}"]`)
    )
      return;
    // A picker lives in a portal. After committing, prefer its exact opener
    // even when a member moved out of its group or into a slot schedule.
    const opener =
      focus.picker &&
      body?.querySelector<HTMLButtonElement>(
        `[data-quick-for="${CSS.escape(focus.picker)}"]`,
      );
    if (opener) {
      restoreGraphCardFocus(opener);
      return;
    }
    // A removed canvas card has no opener. Stay in the drawing, including
    // when the inspector is hidden and the selection is inside a group.
    const id =
      frame && (focus.picker || focus.card)
        ? ((focus.picker && displayedCard(frame.layout, focus.picker)?.id) ??
          (focus.card && displayedCard(frame.layout, focus.card)?.id) ??
          displayedCard(frame.layout, graph.selected)?.id ??
          frame.graph.anchor)
        : undefined;
    const card =
      id &&
      body?.querySelector<HTMLButtonElement>(`[data-graph-node="${CSS.escape(id)}"]`);
    if (!card) inspectorHeading.current?.focus({ preventScroll: true });
    // A keyboard removal can leave its fallback far outside a large stack.
    // Allow the normal focus-visible reveal unless another gesture took over.
    else if (focus.removalIntent === cameraIntent.current)
      card.focus({ preventScroll: true });
    else restoreGraphCardFocus(card);
  }, [frame, graph.selected, graph.branches, activeBody, inspectorHeading]);

  function registerCameraIntent() {
    cameraIntent.current++;
    pendingExpansion.current = undefined;
    setExpansionOverflow(false);
  }

  function consumeExpansion(version: symbol) {
    const request = pendingExpansion.current;
    if (request?.version !== version || fullscreenActive.current !== fullscreen) return;
    pendingExpansion.current = undefined;
    return request;
  }

  function queueExpansion(
    id: string,
    intent: number,
    before: GraphFrame,
    after: GraphFrame,
  ) {
    if (intent === cameraIntent.current) {
      // Several queued commits can reach the canvas in a single React render.
      const queued = pendingExpansion.current;
      const changed = new Set(queued?.changed);
      if (before.branch && !after.branch) {
        for (const [key, edge] of after.canvas.relations) {
          const prior = before.canvas.relations.get(key);
          if (!prior) continue;
          const old = new Set(editableUses(prior));
          if (editableUses(edge).some((use) => !old.has(use))) {
            changed.add(edge.source);
            changed.add(edge.target);
          }
        }
      }
      pendingExpansion.current = {
        changed,
        version: after.version,
        anchor: id,
        before:
          !after.branch && before.branch
            ? before.branch.full.layout
            : (queued?.before ?? before.layout),
      };
    }
  }
  function retryIncomingConnections(
    retryIncoming: Parameters<GraphSession["recoverInitialIncoming"]>[0],
  ) {
    if (
      document.activeElement?.closest('[aria-label="Initial incoming connections"]')
    ) {
      const anchor = activeBody.current?.querySelector<HTMLButtonElement>(
        `[data-graph-node="${CSS.escape(graph.rootId)}"]`,
      );
      if (anchor) restoreGraphCardFocus(anchor);
    }
    const intent = cameraIntent.current;
    void graph.recoverInitialIncoming(retryIncoming, (before, after) => {
      queueExpansion(graph.rootId, intent, before, after);
    });
  }
  const [confirmation, setConfirmation] = useState<{
    version: symbol;
    anchor?: string;
    effects: RemovalPlan["effects"];
    group?: Extract<GraphEdit, { kind: "remove-group" }>;
    run: () => void;
    trigger: HTMLElement;
  }>();
  const stale =
    confirmation &&
    (!frame ||
      confirmation.version !== frame.version ||
      confirmation.anchor !== frame.branch?.anchor ||
      (confirmation.group && !matchesGroup(frame, confirmation.group)));
  const [restore, setRestore] = useState<{ id: string; trigger: HTMLElement }>();
  if (stale) {
    setConfirmation(undefined);
    if (confirmation.group)
      setRestore({ id: confirmation.group.id, trigger: confirmation.trigger });
  }
  useEffect(() => {
    if (!restore) return;
    const { id, trigger } = restore;
    const fallback = activeBody.current?.querySelector<HTMLButtonElement>(
      `[data-graph-node="${CSS.escape(id)}"]`,
    );
    if (trigger.isConnected) restoreGraphCardFocus(trigger);
    else if (fallback) restoreGraphCardFocus(fallback);
  }, [activeBody, restore]);
  function closeConfirmation(trigger?: HTMLElement) {
    setConfirmation(undefined);
    // Restore the opener before the edit snapshots focus. If the edit
    // removes that control, the regular card/inspector fallback takes over.
    if (trigger) restoreGraphCardFocus(trigger);
  }
  function operate(command: GraphEdit | RemovalPlan, trigger: HTMLElement) {
    if (!frame) return;
    if ("edit" in command) {
      if (command.version === frame.version && command.anchor === frame.branch?.anchor)
        apply(command, trigger);
      return;
    }
    switch (command.kind) {
      case "add-rows":
      case "draw-line":
      case "add":
      case "incoming":
      case "restore":
        apply(command, trigger);
        return;
      case "unpin":
      case "hide":
        if (frame.branch) break;
        apply(command, trigger);
        return;
    }
    const plan = planRemoval(frame, command);
    if (!plan) return;
    if (plan.effects.wider) {
      setConfirmation({
        effects: plan.effects,
        anchor: plan.anchor,
        group: command.kind === "remove-group" ? command : undefined,
        version: plan.version,
        trigger,
        run: () => {
          closeConfirmation(trigger);
          apply(plan, trigger);
        },
      });
      return;
    }
    apply(plan, trigger);
  }
  function apply(command: GraphEdit | RemovalPlan, trigger: HTMLElement) {
    const edit = "edit" in command ? command.edit : command;
    const { id } = edit;
    const direction = expansionDirection(edit);
    const expanding = !!direction;
    if (!expanding) registerCameraIntent();
    const intent = cameraIntent.current;
    const hadFocus = document.activeElement === trigger;
    graph.operate(command, (before, after) => {
      if (expanding) queueExpansion(id, intent, before, after);
      if (before.branch && !after.branch) {
        setNotice({
          version: after.version,
          text: !after.canvas.items.has(before.branch.anchor)
            ? "Branch removed. Showing full graph."
            : expanding
              ? "Showing new connections in full graph."
              : "Showing full graph.",
        });
      }
      if (edit.kind === "add-rows") {
        const { additions } = edit;
        onPickerAdd(
          after.version,
          additions.length === 1
            ? "Added " + additions[0].row.choice.label
            : "Added " + additions.length + " connections",
        );
      }
      // Drawing a focused incoming member opens its exact group. Keep a
      // bulk draw across unrelated groups on the original subject.
      const focusedChoice =
        edit.kind === "add" || edit.kind === "draw-line"
          ? edit.choice
          : edit.kind === "add-rows" && edit.additions.length === 1
            ? edit.additions[0].row.choice
            : undefined;
      if (
        intent === cameraIntent.current &&
        (edit.kind !== "add-rows" || graph.selected === id) &&
        direction === "up" &&
        focusedChoice?.kind === "access" &&
        focusedChoice.contribution &&
        after.canvas.items.has(focusedChoice.source)
      ) {
        const { contribution, source, route } = focusedChoice;
        pendingTarget.current = {
          subject: source,
          section: accessSection(route, false, focusedChoice.fromLink).key,
          focus: {
            decision: contribution.decision_id,
            group: contribution.group_id,
            member: route.id,
          },
          explicit: true,
        };
        return;
      }
      const active = document.activeElement;
      const focused =
        active === document.body && hadFocus
          ? trigger
          : active instanceof HTMLElement
            ? active
            : undefined;
      if (!focused || !activeBody.current?.contains(focused)) return;
      const picker = focused.closest<HTMLElement>("[data-picker]")?.dataset.picker;
      focusBeforeChange.current = {
        element: focused,
        removalIntent:
          edit.kind === "remove-card" && focused.matches(":focus-visible")
            ? intent
            : undefined,
        picker,
        card: picker || edit.kind === "remove-group" ? id : cardIdForControl(focused),
      };
    });
  }

  return {
    notice: notice?.version === frame?.version ? notice?.text : undefined,
    confirmation: stale ? undefined : confirmation,
    cancelRemoval: () => closeConfirmation(confirmation?.trigger),
    registerCameraIntent,
    consumeExpansion,
    expansionOverflow,
    setExpansionOverflow,
    operate,
    retryIncomingConnections,
  };
}
