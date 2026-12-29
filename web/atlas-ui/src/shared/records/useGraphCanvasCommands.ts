import { useEffect, useRef, useState, type RefObject } from "react";
import { removalEffects } from "./progressionGraphProposal";
import { displayedCard } from "./progressionGraphDisplay";
import { restoreGraphCardFocus } from "./ProgressionGraphCanvas";
import type { ListTarget } from "./ProgressionListLayout";
import type { GraphChoice, GraphDirection } from "./progressionGraphModel";
import type {
  GraphAction,
  GraphScope,
  useProgressionGraph,
} from "./progressionGraphSession";
import type { GraphFrame } from "./progressionGraphTransition";
import type { ExpansionFraming } from "./progressionGraphCamera";
import { accessSection } from "./progressionSections";

type GraphSession = ReturnType<typeof useProgressionGraph>;

// Snapshot the focused control before the session replaces nodes, then restore
// focus only if the control disappeared and the reader has not moved elsewhere.
export function useGraphCanvasCommands({
  graph,
  activeBody,
  inspectorHeading,
  fullscreenActive,
  fullscreen,
  pendingTarget,
}: {
  graph: GraphSession;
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
  const focusBeforeChange = useRef<{
    element: HTMLElement;
    card?: string;
    group?: string;
    direction?: GraphDirection;
  }>(null);

  useEffect(() => {
    const focus = focusBeforeChange.current;
    if (!focus) return;
    const active = document.activeElement;
    if (active !== focus.element && active !== document.body) {
      focusBeforeChange.current = null;
      return;
    }
    if (focus.element.isConnected) return;
    focusBeforeChange.current = null;
    const card =
      focus.card &&
      [
        ...(activeBody.current?.querySelectorAll<HTMLButtonElement>(
          "[data-graph-node]",
        ) ?? []),
      ].find(
        (node) =>
          !node.closest("[data-member]") &&
          node.dataset.graphNode ===
            (frame && focus.card
              ? displayedCard(frame.layout, focus.card)?.id
              : focus.card),
      );
    const action = focus.direction
      ? inspectorHeading.current
          ?.closest("aside")
          ?.querySelector<HTMLButtonElement>(`[data-expand="${focus.direction}"]`)
      : null;
    const groupAction =
      focus.group &&
      activeBody.current?.querySelector<HTMLButtonElement>(
        `[data-group-key="${CSS.escape(focus.group)}"] button`,
      );
    if (card) restoreGraphCardFocus(card);
    else
      (groupAction || action || inspectorHeading.current)?.focus({
        preventScroll: true,
      });
  }, [frame, graph.branches, activeBody, inspectorHeading]);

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
      pendingExpansion.current = {
        version: after.version,
        anchor: id,
        before: queued?.before ?? before.layout,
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
    effects: ReturnType<typeof removalEffects>;
    run: () => void;
    trigger: HTMLElement;
  }>();
  function operate(
    id: string,
    action: GraphAction,
    trigger: HTMLElement,
    choice?: GraphChoice,
    scope?: GraphScope,
  ) {
    if (
      frame &&
      (action === "remove" || action === "collapse-up" || action === "collapse-down")
    ) {
      const proposal = graph.propose(id, action, scope);
      if (!proposal) return;
      const effects = removalEffects(frame, proposal, id, action === "remove");
      if (effects.wider) {
        setConfirmation({
          effects,
          version: frame.version,
          trigger,
          run: () => {
            setConfirmation(undefined);
            apply(
              id,
              action,
              trigger,
              choice,
              scope ? { ...scope, version: frame.version } : undefined,
            );
          },
        });
        return;
      }
    }
    apply(id, action, trigger, choice, scope);
  }
  function apply(
    id: string,
    action: GraphAction,
    trigger: HTMLElement,
    choice?: GraphChoice,
    scope?: GraphScope,
  ) {
    const expanding = action === "up" || action === "down";
    if (!expanding) registerCameraIntent();
    const intent = cameraIntent.current;
    const hadFocus = document.activeElement === trigger;
    graph.operate(
      id,
      action,
      (before, after) => {
        if (expanding) queueExpansion(id, intent, before, after);
        // Drawing a focused incoming member opens its exact group. Keep a
        // bulk draw across unrelated groups on the original subject.
        const focusedChoice =
          choice ?? (scope?.choices.length === 1 ? scope.choices[0] : undefined);
        if (
          intent === cameraIntent.current &&
          !scope?.owner &&
          action === "up" &&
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
        const card = focused
          .closest(".progression-graph__node")
          ?.querySelector<HTMLButtonElement>("[data-graph-node]");
        if (
          focused === trigger &&
          trigger.hasAttribute("data-direction") &&
          card &&
          !card.closest("[data-member]")
        ) {
          restoreGraphCardFocus(card);
          return;
        }
        const fold = focused.dataset.collapse;
        focusBeforeChange.current = {
          element: focused,
          group: focused.closest<HTMLElement>("[data-group-key]")?.dataset.groupKey,
          card: card?.dataset.graphNode,
          direction: fold === "up" || fold === "down" ? fold : undefined,
        };
      },
      choice,
      undefined,
      scope,
    );
  }

  return {
    confirmation: confirmation?.version === frame?.version ? confirmation : undefined,
    cancelRemoval: () => {
      setConfirmation(undefined);
      confirmation?.trigger.focus({ preventScroll: true });
    },
    registerCameraIntent,
    consumeExpansion,
    expansionOverflow,
    setExpansionOverflow,
    operate,
    retryIncomingConnections,
  };
}
