import { afterContextualBack, traverseContextualBack } from "./desktopMacHistory";
import { useRouter, type HistoryState } from "@tanstack/react-router";
import { useCallback, useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { isPrimaryActivation } from "./navigation";
import type { AtlasRouter } from "./router";

const frameLimit = 48;

function retainedPrefix(steps: ContextualStep[]) {
  return steps.slice(1 - frameLimit);
}

export type DraftTraversal = (from: Entry, to: Entry) => boolean;
type Entry = Pick<AtlasRouter["history"]["location"], "href" | "state">;

export type ContextualStep = {
  owner: string;
  id: string;
  index: number;
  baseHref?: string;
  graph?: GraphOrigin;
};

type GraphOrigin = { root: string; key: string; index: number; href: string };
type GraphEntry = { step: ContextualStep; key?: string };
const graphEntriesByRouter = new WeakMap<AtlasRouter, Map<string, GraphEntry>>();

function graphEntries(router: AtlasRouter) {
  let entries = graphEntriesByRouter.get(router);
  if (!entries) {
    entries = new Map();
    graphEntriesByRouter.set(router, entries);
  }
  return entries;
}

function entryKey(location: Entry) {
  return location.state.__TSR_key ?? location.href;
}

// A direct graph link can use literal colons in its record key. Router
// re-encodes the query when pushing the drawer's same-page history step.
function sameGraphAddress(a: string, b: string) {
  if (a === b) return true;
  const query = (href: string) =>
    href.replace(/\?[^#]*/, (part) => "?" + new URLSearchParams(part).toString());
  return query(a) === query(b);
}

function matchesGraphBase(location: Entry, graph: GraphOrigin) {
  return (
    location.href === graph.href &&
    location.state.__TSR_index === graph.index &&
    entryKey(location) === graph.key
  );
}

function latestStep(location: Entry) {
  const steps = location.state.atlasContextualSteps;
  return steps?.[steps.length - 1];
}

function liveGraphEntry(router: AtlasRouter, location: Entry) {
  const step = latestStep(location);
  const entries = graphEntriesByRouter.get(router);
  const known = step && entries?.get(step.id);
  const graph = known?.step.graph;
  if (
    !step ||
    !known ||
    !graph ||
    known.step.owner !== step.owner ||
    step.graph?.root !== graph.root ||
    step.graph.key !== graph.key ||
    step.graph.index !== graph.index ||
    step.graph.href !== graph.href ||
    known.step.index !== step.index ||
    step.index !== location.state.__TSR_index ||
    !sameGraphAddress(graph.href, location.href) ||
    known.key !== entryKey(location) ||
    entries?.get(graph.root)?.step.owner !== step.owner
  )
    return;
  return known;
}

/** Resolve the visit only for a live contextual entry under this Router. */
export function contextualGraphVisit(router: AtlasRouter, location: Entry) {
  return liveGraphEntry(router, location)?.step.graph?.key;
}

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
      from.state.__TSR_index <= location.state.__TSR_index ||
      liveGraphEntry(router, location)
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

type FramePair<Frame> = {
  baseKey?: string;
  entryKey?: string;
  before: Frame;
  after: Frame;
  graph?: GraphOrigin;
} & RetiredStep;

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
  // A closing drawer may retire its frames before native Back settles.
  const returning = useRef(new Map<string, FramePair<Frame>>());
  const transitioning = useRef(new Set<string>());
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
    const entries = graphEntries(router);
    const unsubscribe = history.subscribe(({ action, location }) => {
      const top = latestStep(location);
      if (
        action.type === "PUSH" &&
        top?.owner === owner &&
        top.index === location.state.__TSR_index
      ) {
        const frame = frames.current.get(top.id);
        if (frame && !frame.entryKey) frame.entryKey = entryKey(location);
      }
      const accepted = top && entries.get(top.id);
      if (
        action.type === "PUSH" &&
        accepted?.key === undefined &&
        accepted?.step.owner === owner &&
        accepted.step.index === location.state.__TSR_index &&
        accepted.step.graph &&
        sameGraphAddress(accepted.step.graph.href, location.href)
      )
        accepted.key = entryKey(location);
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
      const outgoingGraph = outgoing && frames.current.get(outgoing.id)?.graph;
      const incomingGraph = incoming && frames.current.get(incoming.id)?.graph;
      if (
        (outgoingGraph && !liveGraphEntry(router, from)) ||
        (incomingGraph && !liveGraphEntry(router, location))
      ) {
        onExit();
        return;
      }

      const departingFrame =
        outgoing && !isRetired(outgoing) && frames.current.get(outgoing.id);
      if (departingFrame) {
        const snapshot = onCapture();
        if (snapshot !== undefined) departingFrame.after = snapshot;
      }

      const arrivingFrame =
        incoming && !isRetired(incoming) && frames.current.get(incoming.id);
      if (arrivingFrame) {
        if (incomingGraph && !outgoing && !matchesGraphBase(from, incomingGraph)) {
          onExit();
          return;
        }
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

      const root = fromSteps.find(
        (step) => step.owner === owner && frames.current.has(step.id),
      );
      const baseline = root && frames.current.get(root.id);
      if (root && baseline) {
        // The owned return callback handles graph retirement even with sync history.
        if (baseline.graph && transitioning.current.has(root.id)) return;
        if (
          !isRetired(root) &&
          location.state.__TSR_index === root.index - 1 &&
          (!baseline.graph || matchesGraphBase(location, baseline.graph))
        )
          onRestore(baseline.before);
        else onExit();
      }
    });
    return () => {
      mounted = false;
      unsubscribe();
      for (const [id, entry] of entries)
        if (entry.step.owner === owner) entries.delete(id);
    };
  }, [owner, router]);

  const currentSteps = useCallback(
    () => router?.history.location.state.atlasContextualSteps ?? [],
    [router],
  );

  const enter = useCallback(
    (
      before: Frame,
      after: Frame,
      existingOrigin?: { index: number; href: string },
      graphOrigin = false,
    ) => {
      if (!router) return;
      const { history } = router;
      // Settle an optimistic route replacement before creating the view entry.
      history.flush();
      const location = history.location;
      const steps = currentSteps();
      if (existingOrigin && existingOrigin.index + 1 !== location.state.__TSR_index)
        return;
      const latest = lastStep(steps, owner);
      const previous = latest && frames.current.get(latest.id);
      if (previous) previous.after = before;
      const id = crypto.randomUUID();
      const graph = graphOrigin
        ? {
            root: id,
            key: entryKey(location),
            index: location.state.__TSR_index,
            href: location.href,
          }
        : liveGraphEntry(router, location)?.step.graph;
      const step = {
        owner,
        id,
        index: location.state.__TSR_index + (existingOrigin ? 0 : 1),
        baseHref: existingOrigin?.href ?? location.href,
        graph: graphOrigin || previous?.graph === graph ? graph : undefined,
      };
      frames.current.set(step.id, {
        baseKey: existingOrigin ? undefined : entryKey(location),
        before,
        after,
        index: step.index,
        baseHref: step.baseHref,
        graph: step.graph,
      });
      if (step.graph) graphEntries(router).set(step.id, { step });
      if (frames.current.size > frameLimit) {
        const oldest = frames.current.keys().next().value!;
        frames.current.delete(oldest);
        graphEntries(router).delete(oldest);
      }

      // Carry all unrelated Router state through a same-address view change.
      void router.navigate({
        href: location.href,
        replace: Boolean(existingOrigin),
        state: {
          ...location.state,
          atlasContextualSteps: [...retainedPrefix(steps), step],
        },
        resetScroll: false,
        hashScrollIntoView: false,
      });
      return step.id;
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
    (after: Frame, handle?: string) => {
      const id = handle ?? lastStep(currentSteps(), owner)?.id;
      const frame = id && frames.current.get(id);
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
        (step.graph ? sameGraphAddress(from.href, to.href) : from.href === to.href) &&
        Math.abs(from.state.__TSR_index - to.state.__TSR_index) === 1 &&
        ((left && right) ||
          step.index - 1 === Math.min(from.state.__TSR_index, to.state.__TSR_index)),
      );
    },
    [owner],
  );

  // Only the owner of the single added/removed live frame can prove this
  // traversal stays in a draft. A matching ancestor also occurs on unrelated pushes.
  const ownsTraversal = useCallback(
    (from: Entry, to: Entry) => {
      const backwards = from.state.__TSR_index > to.state.__TSR_index;
      const [base, child] = backwards ? [to, from] : [from, to];
      const step = latestStep(child);
      if (
        !step ||
        step.owner !== owner ||
        step.index !== child.state.__TSR_index ||
        base.state.__TSR_index + 1 !== step.index ||
        (step.graph
          ? !sameGraphAddress(base.href, child.href)
          : base.href !== child.href)
      )
        return false;
      const frame =
        frames.current.get(step.id) ??
        (backwards ? returning.current.get(step.id) : undefined);
      if (
        !frame ||
        frame.index !== step.index ||
        frame.baseHref !== base.href ||
        frame.baseKey !== entryKey(base) ||
        frame.entryKey !== entryKey(child)
      )
        return false;
      const prefix = retainedPrefix(base.state.atlasContextualSteps ?? []);
      const steps = child.state.atlasContextualSteps ?? [];
      return (
        steps.length === prefix.length + 1 &&
        prefix.every(
          (prev, i) =>
            prev.id === steps[i]?.id &&
            prev.owner === steps[i]?.owner &&
            prev.index === steps[i]?.index,
        )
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

  const returnToOffset = useCallback(
    (
      offset: number,
      onReturned?: () => void,
      onInterrupted?: () => void,
      graph?: GraphOrigin,
    ) => {
      if (!router?.history.canGoBack()) return false;
      const destination = ownedSuffix();
      if (!destination) return false;
      const { suffix, base, index, target: baseIndex } = destination;
      const target = baseIndex + offset;
      if (target < baseIndex || target >= index) return false;
      const matchesEntry = (location: Entry) => {
        if (location.state.__TSR_index === baseIndex)
          return graph
            ? matchesGraphBase(location, graph)
            : location.href === base.baseHref;
        if (graph) return liveGraphEntry(router, location)?.step.graph === graph;
        return suffix.some(
          (step) =>
            step.index === location.state.__TSR_index &&
            location.state.atlasContextualSteps?.some((known) => known.id === step.id),
        );
      };
      if (onReturned) {
        const history = router.history;
        const unsubscribe = history.subscribe(({ action, location }) => {
          if (
            action.type === "PUSH" ||
            action.type === "REPLACE" ||
            location.state.__TSR_index >= index ||
            location.state.__TSR_index < target ||
            (graph && location.state.__TSR_index > target && !matchesEntry(location))
          ) {
            unsubscribe();
            onInterrupted?.();
          } else if (location.state.__TSR_index === target) {
            unsubscribe();
            if (!matchesEntry(location)) {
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
      traverseContextualBack(router.history, target, matchesEntry);
      return true;
    },
    [ownedSuffix, router],
  );
  // A named destination belongs to the original visit. Never reinterpret it
  // relative to the oldest step still in the rolling window.
  const returnToIndex = useCallback(
    (index: number | undefined) => {
      const destination = ownedSuffix();
      return (
        index !== undefined &&
        !!destination &&
        returnToOffset(index - destination.target)
      );
    },
    [ownedSuffix, returnToOffset],
  );
  const returnToBase = useCallback(
    (onReturned?: () => void, onInterrupted?: () => void) =>
      returnToOffset(0, onReturned, onInterrupted),
    [returnToOffset],
  );
  const returnToPrevious = useCallback(() => {
    const destination = ownedSuffix();
    const last = destination && lastStep(destination.suffix, owner);
    return Boolean(
      destination && last && returnToOffset(last.index - destination.target - 1),
    );
  }, [ownedSuffix, owner, returnToOffset]);

  const retire = useCallback(
    (
      returnToOrigin = true,
      onReturned?: () => void,
      onInterrupted?: () => void,
      graphHandoff?: { handle: string; remember: () => void },
    ) => {
      returning.current.clear();
      if (!returnToOrigin && router) {
        for (const id of transitioning.current) graphEntries(router).delete(id);
        transitioning.current.clear();
      }
      if (!frames.current.size) return false;
      const destination = returnToOrigin ? ownedSuffix() : undefined;
      const graph = destination?.base.graph;
      if (
        graphHandoff &&
        (!router?.history.canGoBack() ||
          !destination ||
          !graph ||
          graph.root !== graphHandoff.handle ||
          destination.target !== graph.index ||
          destination.suffix[0]?.id !== graphHandoff.handle ||
          destination.suffix.some(
            (step) =>
              step.owner !== owner || frames.current.get(step.id)?.graph !== graph,
          ) ||
          liveGraphEntry(router, router.history.location)?.step.graph !== graph)
      )
        return false;
      graphHandoff?.remember();
      const graphFrames = [...frames.current].filter(([, frame]) => frame.graph);
      for (const [id] of graphFrames) transitioning.current.add(id);
      const returningFrames = new Map<string, FramePair<Frame>>();
      if (returnToOrigin && destination) {
        for (const step of destination.suffix) {
          const frame = frames.current.get(step.id);
          if (frame) returningFrames.set(step.id, frame);
        }
        returning.current = returningFrames;
      }
      const release = () => {
        returningFrames.clear();
        if (!router) return;
        for (const [id] of graphFrames) {
          graphEntries(router).delete(id);
          transitioning.current.delete(id);
        }
      };
      if (router) {
        const entries = retiredSteps(router);
        for (const [id, { index, baseHref }] of frames.current)
          entries.set(id, { index, baseHref });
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
      const traveling =
        returnToOrigin &&
        returnToOffset(
          0,
          graphFrames.length || returningFrames.size
            ? () => {
                release();
                onReturned?.();
              }
            : onReturned,
          graphFrames.length || returningFrames.size
            ? () => {
                release();
                onInterrupted?.();
              }
            : onInterrupted,
          graph,
        );
      if (!traveling) release();
      frames.current.clear();
      setDepth(0);
      return traveling;
    },
    [ownedSuffix, owner, returnToOffset, router],
  );

  const cancelLatest = useCallback(() => {
    const step = lastStep(currentSteps(), owner);
    const frame = step && frames.current.get(step.id);
    if (!router || !step || !frame) return;
    const history = router.history;
    const entry = history.location;
    const stop =
      frame.graph &&
      history.subscribe(({ location }) => {
        if (!sameLocation(entry, location)) {
          stop?.();
          graphEntries(router).delete(step.id);
        }
      });
    if (!back()) {
      stop?.();
      return;
    }
    retiredSteps(router).set(step.id, { index: step.index, baseHref: frame.baseHref });
    frames.current.delete(step.id);
    setDepth((current) => Math.max(0, current - 1));
  }, [back, currentSteps, owner, router]);

  return {
    enter,
    back,
    retire,
    returnToBase,
    returnToIndex,
    returnToPrevious,
    replaceFrame,
    containsTraversal,
    ownsTraversal,
    cancelLatest,
    updateOrigin,
    available: Boolean(router),
    canGoBack: depth > 0,
    depth,
  };
}
