import { afterContextualBack, traverseContextualBack } from "./desktopMacHistory";
import { useRouter, type HistoryState } from "@tanstack/react-router";
import { useCallback, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { isPrimaryActivation } from "./navigation";
import type { AtlasRouter } from "./router";

type Entry = Pick<AtlasRouter["history"]["location"], "href" | "state">;

export type ContextualStep = {
  owner: string;
  id: string;
  index: number;
  baseHref?: string;
};

type RetiredStep = { index: number; baseHref: string };
const retiredByRouter = new WeakMap<AtlasRouter, Map<string, RetiredStep>>();

function retiredSteps(router: AtlasRouter) {
  const existing = retiredByRouter.get(router);
  if (existing) return existing;

  const entries = new Map<string, RetiredStep>();
  const history = router.history;
  let previous = history.location;
  history.subscribe(({ action, location }) => {
    const from = previous;
    previous = location;
    if (
      action.type === "PUSH" ||
      action.type === "REPLACE" ||
      from.state.__TSR_index <= location.state.__TSR_index
    )
      return;
    const steps = location.state.atlasContextualSteps ?? [];
    let target = location.state.__TSR_index;
    for (let i = steps.length - 1; i >= 0; i--) {
      const step = steps[i]!;
      const retired = entries.get(step.id);
      if (!retired || retired.index !== target || retired.baseHref !== location.href)
        break;
      target -= 1;
    }
    if (target >= location.state.__TSR_index) return;
    afterContextualBack(history, (settled) => {
      if (!sameLocation(location, settled) || !history.canGoBack()) return;
      traverseContextualBack(history, target, (entry) => entry.href === location.href);
    });
  });
  retiredByRouter.set(router, entries);
  return entries;
}

type FramePair<Frame> = { before: Frame; after: Frame } & RetiredStep;

const routerSessions = new WeakMap<AtlasRouter, string>();

export function rememberReturnOrigin(router: AtlasRouter) {
  const current = router.history.location;
  let session = routerSessions.get(router);
  if (!session) {
    session = crypto.randomUUID();
    routerSessions.set(router, session);
  }
  return {
    atlasReturnOrigin: {
      href: current.href,
      index: current.state.__TSR_index,
      session,
    },
  } satisfies HistoryState;
}

export function traverseToReturnOrigin(
  router: AtlasRouter,
  matches: (href: string) => boolean,
) {
  const { state } = router.history.location;
  const origin = state.atlasReturnOrigin;
  if (!origin || origin.session !== routerSessions.get(router) || !matches(origin.href))
    return false;

  const distance = state.__TSR_index - origin.index;
  const nested = (state.atlasContextualSteps ?? []).slice(-(distance - 1));
  if (
    distance <= 0 ||
    !router.history.canGoBack() ||
    (distance > 1 &&
      (nested.length !== distance - 1 ||
        !nested.every((step, i) => step.index === origin.index + i + 2)))
  )
    return false;

  traverseContextualBack(router.history, origin.index, (entry) => {
    if (entry.state.__TSR_index === origin.index) return matches(entry.href);
    return (
      entry.state.atlasReturnOrigin?.session === origin.session &&
      entry.state.atlasReturnOrigin.index === origin.index &&
      (entry.state.__TSR_index === origin.index + 1 ||
        nested.some(
          (step) =>
            step.index === entry.state.__TSR_index &&
            entry.state.atlasContextualSteps?.some((known) => known.id === step.id),
        ))
    );
  });
  return true;
}

export function returnToOrigin(
  router: AtlasRouter,
  event: Parameters<typeof isPrimaryActivation>[0] & { preventDefault(): void },
  matches: (href: string) => boolean,
) {
  if (isPrimaryActivation(event) && traverseToReturnOrigin(router, matches))
    event.preventDefault();
}

function lastStep(steps: ContextualStep[], owner: string) {
  for (let index = steps.length - 1; index >= 0; index--) {
    if (steps[index]?.owner === owner) return steps[index];
  }
}

function sameLocation(a: Entry, b: Entry) {
  return (
    a.href === b.href &&
    a.state.__TSR_index === b.state.__TSR_index &&
    a.state.__TSR_key === b.state.__TSR_key
  );
}

/**
 * Router owns traversal. An opaque entry ID links a same-page history step to
 * the live view's transient state. A loaded URL alone cannot restore a draft
 * or repeat the operation that originally opened a contextual view.
 */
export function useContextualBack<Frame>(
  restore: (frame: Frame) => void,
  capture?: () => Frame | undefined,
  exit?: () => void,
) {
  const router = useRouter<AtlasRouter>({ warn: false });
  const [owner] = useState(() => crypto.randomUUID());
  const frames = useRef(new Map<string, FramePair<Frame>>());
  const [depth, setDepth] = useState(0);
  const onRestore = useEffectEvent(restore);
  const onCapture = useEffectEvent(() => capture?.());
  const onExit = useEffectEvent(() => exit?.());

  useLayoutEffect(() => {
    if (!router) return;
    const history = router.history;
    let previous = history.location;
    const isRetired = (step: ContextualStep) =>
      retiredByRouter.get(router)?.has(step.id);
    function updateDepth(location: Entry) {
      const eligible = (location.state.atlasContextualSteps ?? []).filter(
        (step) =>
          step.owner === owner && frames.current.has(step.id) && !isRetired(step),
      );
      const active = eligible[eligible.length - 1];
      setDepth(
        active && active.index === location.state.__TSR_index ? eligible.length : 0,
      );
    }
    let mounted = true;
    queueMicrotask(() => {
      if (mounted) updateDepth(history.location);
    });
    const unsubscribe = history.subscribe(({ action, location }) => {
      updateDepth(location);
      const from = previous;
      previous = location;
      if (sameLocation(from, location)) return;
      if (action.type === "PUSH" || action.type === "REPLACE") return;
      const fromSteps = from.state.atlasContextualSteps ?? [];
      const toSteps = location.state.atlasContextualSteps ?? [];
      const outgoing = lastStep(fromSteps, owner);
      const incoming = lastStep(toSteps, owner);
      if (outgoing?.id === incoming?.id) return;

      const departingFrame =
        outgoing && !isRetired(outgoing) && frames.current.get(outgoing.id);
      if (departingFrame) {
        const snapshot = onCapture();
        if (snapshot !== undefined) departingFrame.after = snapshot;
      }

      const arrivingFrame =
        incoming && !isRetired(incoming) && frames.current.get(incoming.id);
      if (arrivingFrame) {
        if (!outgoing && location.state.__TSR_index > from.state.__TSR_index) {
          const root = toSteps.find((step) => step.owner === owner);
          const baseline = root && frames.current.get(root.id);
          if (baseline && root.index === from.state.__TSR_index + 1) {
            const snapshot = onCapture();
            if (snapshot !== undefined) baseline.before = snapshot;
          }
        }
        onRestore(arrivingFrame.after);
        return;
      }

      const root = fromSteps.find((step) => step.owner === owner);
      const baseline = root && frames.current.get(root.id);
      if (root && baseline) {
        if (!isRetired(root) && location.state.__TSR_index === root.index - 1)
          onRestore(baseline.before);
        else onExit();
      }
    });
    return () => {
      mounted = false;
      unsubscribe();
    };
  }, [owner, router]);

  const currentSteps = useCallback(
    () => router?.history.location.state.atlasContextualSteps ?? [],
    [router],
  );

  const enter = useCallback(
    (before: Frame, after: Frame, existingOrigin?: { index: number; href: string }) => {
      if (!router) return;
      const { history } = router;
      const location = history.location;
      const steps = currentSteps();
      if (existingOrigin && existingOrigin.index + 1 !== location.state.__TSR_index)
        return;
      const latest = lastStep(steps, owner);
      const previous = latest && frames.current.get(latest.id);
      if (previous) previous.after = before;
      const step = {
        owner,
        id: crypto.randomUUID(),
        index: location.state.__TSR_index + (existingOrigin ? 0 : 1),
        baseHref: existingOrigin?.href ?? location.href,
      };
      frames.current.set(step.id, {
        before,
        after,
        index: step.index,
        baseHref: step.baseHref,
      });
      if (frames.current.size > 48)
        frames.current.delete(frames.current.keys().next().value!);

      // Settle an optimistic route replacement before creating the view entry.
      history.flush();
      // Carry all unrelated Router state through a same-address view change.
      void router.navigate({
        href: location.href,
        replace: Boolean(existingOrigin),
        state: { ...location.state, atlasContextualSteps: [...steps.slice(-47), step] },
        resetScroll: false,
        hashScrollIntoView: false,
      });
    },
    [currentSteps, owner, router],
  );

  const back = useCallback(() => {
    const step = lastStep(currentSteps(), owner);
    if (
      !router ||
      !step ||
      !frames.current.has(step.id) ||
      step.index !== router.history.location.state.__TSR_index ||
      !router.history.canGoBack()
    )
      return false;
    router.history.back();
    return true;
  }, [currentSteps, owner, router]);

  const replaceFrame = useCallback(
    (after: Frame) => {
      const step = lastStep(currentSteps(), owner);
      const frame = step && frames.current.get(step.id);
      if (frame) frame.after = after;
    },
    [currentSteps, owner],
  );

  const containsTraversal = useCallback(
    (from: Entry, to: Entry) => {
      const left = lastStep(from.state.atlasContextualSteps ?? [], owner);
      const right = lastStep(to.state.atlasContextualSteps ?? [], owner);
      const step = left ?? right;
      return Boolean(
        step &&
        frames.current.has(step.id) &&
        from.href === to.href &&
        Math.abs(from.state.__TSR_index - to.state.__TSR_index) === 1 &&
        ((left && right) ||
          step.index - 1 === Math.min(from.state.__TSR_index, to.state.__TSR_index)),
      );
    },
    [owner],
  );

  const updateOrigin = useCallback(
    (before: Frame) => {
      const steps = currentSteps().filter((step) => step.owner === owner);
      const current = frames.current.get(steps[steps.length - 1]?.id ?? "");
      const previous = frames.current.get(steps[steps.length - 2]?.id ?? "");
      if (current) current.before = before;
      if (previous) previous.after = before;
    },
    [currentSteps, owner],
  );

  const ownedSuffix = useCallback(() => {
    if (!router) return;
    const steps = currentSteps();
    const start = steps.findIndex(
      (step) => step.owner === owner && frames.current.has(step.id),
    );
    if (start < 0) return;
    const suffix = steps.slice(start);
    const index = router.history.location.state.__TSR_index;
    const base = frames.current.get(suffix[0]!.id)!;
    const target = index - suffix.length;
    if (suffix.every((step, i) => step.index === target + i + 1))
      return { suffix, base, index, target };
  }, [currentSteps, owner, router]);

  const returnToDepth = useCallback(
    (depth: number, onReturned?: () => void, onInterrupted?: () => void) => {
      if (!router?.history.canGoBack()) return false;
      const destination = ownedSuffix();
      if (!destination) return false;
      const { suffix, base, index } = destination;
      const target = destination.target + depth;
      if (target >= index) return false;
      if (onReturned) {
        const history = router.history;
        const unsubscribe = history.subscribe(({ action, location }) => {
          if (
            action.type === "PUSH" ||
            action.type === "REPLACE" ||
            location.state.__TSR_index >= index ||
            location.state.__TSR_index < target
          ) {
            unsubscribe();
            onInterrupted?.();
          } else if (location.state.__TSR_index === target) {
            unsubscribe();
            if (location.href !== base.baseHref) {
              onInterrupted?.();
              return;
            }
            afterContextualBack(history, (settled) => {
              if (sameLocation(location, settled)) onReturned();
              else onInterrupted?.();
            });
          }
        });
      }
      traverseContextualBack(router.history, target, (entry) =>
        entry.state.__TSR_index === destination.target
          ? entry.href === base.baseHref
          : suffix.some(
              (step) =>
                step.index === entry.state.__TSR_index &&
                entry.state.atlasContextualSteps?.some((known) => known.id === step.id),
            ),
      );
      return true;
    },
    [ownedSuffix, router],
  );
  const returnToBase = useCallback(
    (onReturned?: () => void, onInterrupted?: () => void) =>
      returnToDepth(0, onReturned, onInterrupted),
    [returnToDepth],
  );
  const returnToPrevious = useCallback(() => {
    const destination = ownedSuffix();
    const last = destination && lastStep(destination.suffix, owner);
    return Boolean(
      destination && last && returnToDepth(last.index - destination.target - 1),
    );
  }, [ownedSuffix, owner, returnToDepth]);

  const retire = useCallback(
    (returnToOrigin = true, onReturned?: () => void, onInterrupted?: () => void) => {
      if (!frames.current.size) return false;
      if (router) {
        const entries = retiredSteps(router);
        for (const [id, { index, baseHref }] of frames.current)
          entries.set(id, { index, baseHref });
        const destination = returnToOrigin && ownedSuffix();
        if (destination) {
          const href = router.history.location.href;
          // Explicitly ending the parent view also ends its nested same-address views.
          for (const step of destination.suffix) {
            if (step.baseHref === href)
              entries.set(step.id, { index: step.index, baseHref: href });
          }
        }
        while (entries.size > 144) entries.delete(entries.keys().next().value!);
      }
      const traveling = returnToOrigin && returnToBase(onReturned, onInterrupted);
      frames.current.clear();
      setDepth(0);
      return traveling;
    },
    [ownedSuffix, returnToBase, router],
  );

  const cancelLatest = useCallback(() => {
    const step = lastStep(currentSteps(), owner);
    const frame = step && frames.current.get(step.id);
    if (!router || !step || !frame || !back()) return;
    retiredSteps(router).set(step.id, { index: step.index, baseHref: frame.baseHref });
    frames.current.delete(step.id);
    setDepth((current) => Math.max(0, current - 1));
  }, [back, currentSteps, owner, router]);

  return {
    enter,
    back,
    retire,
    returnToBase,
    returnToDepth,
    returnToPrevious,
    replaceFrame,
    containsTraversal,
    cancelLatest,
    updateOrigin,
    available: Boolean(router),
    canGoBack: depth > 0,
    depth,
  };
}
