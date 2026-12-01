import { createBrowserHistory, type RouterHistory } from "@tanstack/react-router";
import {
  invokeDesktop,
  readDesktopAttachment,
  type HistoryDirection,
} from "./desktopBridge";

type Snapshot = { back: boolean; forward: boolean; traversal?: number | null };
type Request =
  | { action: "status" }
  | { action: "go"; direction: HistoryDirection }
  | { action: "rollback"; id: number }
  | { action: "finish"; id: number; superseded: boolean };

const empty: Snapshot = { back: false, forward: false };
let snapshot = empty;
let sequence = 0;
let applied = 0;
const listeners = new Set<() => void>();

function publish(next: Snapshot) {
  if (next.back === snapshot.back && next.forward === snapshot.forward) return;
  snapshot = next;
  listeners.forEach((listener) => listener());
}

export const macHistory = {
  getSnapshot: () => snapshot,
  subscribe(listener: () => void) {
    listeners.add(listener);
    return () => listeners.delete(listener);
  },
  traverse(direction: HistoryDirection) {
    if (snapshot[direction]) void request({ action: "go", direction }).catch(report);
  },
};

async function request(request: Request, token = readDesktopAttachment()?.token) {
  if (!token || token !== readDesktopAttachment()?.token) return undefined;
  const order = ++sequence;
  const result = await invokeDesktop<Snapshot>("desktop_history", { token, request });
  if (token !== readDesktopAttachment()?.token) return undefined;
  if (order > applied) {
    applied = order;
    publish(result);
  }
  return result;
}

function report(error: unknown) {
  console.error("Atlas history command failed", error);
}

type Entry = Pick<RouterHistory["location"], "href" | "state">;
type Pop = {
  token: string;
  source: Entry;
  destination: Entry;
  receipt?: Promise<number | undefined>;
  finish?: { superseded: boolean };
  afterFinish?: () => void;
};

function sameEntry(a: Entry, b: Entry) {
  if (a.href !== b.href) return false;
  // A fragment navigation can leave an entry without Router state. The
  // renderer can match its href while the host still checks the exact item.
  if (a.state?.__TSR_index == null || b.state?.__TSR_index == null) return true;
  return (
    a.state.__TSR_index === b.state.__TSR_index &&
    (a.state.__TSR_key ?? a.state.key) === (b.state.__TSR_key ?? b.state.key)
  );
}

function browserEntry(): Entry {
  const { pathname, search, hash } = window.location;
  return { href: pathname + search + hash, state: window.history.state };
}

type BackWalk = {
  target: number;
  expected: (entry: Entry) => boolean;
  source: Entry;
  token: string;
};

const contextualBack = new WeakMap<
  RouterHistory,
  {
    walk: (target: number, expected: BackWalk["expected"]) => void;
    afterFinish: (onSettled: (entry: Entry) => void) => boolean;
  }
>();

export function traverseContextualBack(
  history: RouterHistory,
  target: number,
  expected: BackWalk["expected"],
) {
  const distance = history.location.state.__TSR_index - target;
  if (distance === 1) history.back();
  else if (distance > 1) {
    const adapter = contextualBack.get(history);
    if (adapter) adapter.walk(target, expected);
    else history.go(-distance);
  }
}

export function afterContextualBack(
  history: RouterHistory,
  onSettled: (entry: Entry) => void,
) {
  if (!contextualBack.get(history)?.afterFinish(onSettled))
    queueMicrotask(() => onSettled(history.location));
}

export function createMacBrowserHistory(): RouterHistory {
  let pop: Pop | undefined;
  let returning: Pop | undefined;
  let attached: string | undefined;
  let destroyed = false;
  let walk: BackWalk | undefined;
  const deferredWrites: Array<() => void> = [];
  const browser = window.history;

  function writeHistory(write: () => void) {
    if (returning) deferredWrites.push(write);
    else write();
  }

  function historyWriter(name: "pushState" | "replaceState") {
    const original = browser[name];
    const stage: History[typeof name] = (...args) =>
      writeHistory(() => original.apply(browser, args));
    let port = stage;
    return {
      get: () => port,
      set: (method: typeof original) => {
        port = method;
        // A direct History write also needs to defer Router's notification.
        // Router's own port writes already publish their optimistic location.
        browser[name] =
          method === stage
            ? original
            : (...args) => writeHistory(() => method.apply(browser, args));
      },
    };
  }

  const pushState = historyWriter("pushState");
  const replaceState = historyWriter("replaceState");
  // Router keeps its browser history, blockers and pop handling. Its private
  // compensation reaches this port after it is ready to consume the return pop.
  const history = createBrowserHistory({
    window: {
      location: window.location,
      document: window.document,
      addEventListener: window.addEventListener.bind(window),
      removeEventListener: window.removeEventListener.bind(window),
      history: {
        get length() {
          return browser.length;
        },
        get state() {
          return browser.state;
        },
        get pushState() {
          return pushState.get();
        },
        set pushState(method: History["pushState"]) {
          pushState.set(method);
        },
        get replaceState() {
          return replaceState.get();
        },
        set replaceState(method: History["replaceState"]) {
          replaceState.set(method);
        },
        back: browser.back.bind(browser),
        forward: browser.forward.bind(browser),
        go(offset?: number) {
          const observed = returning;
          if (observed) {
            void receipt(observed).then((id) => {
              if (id !== undefined) {
                return exchange(observed, () => ({ action: "rollback", id }));
              }
            });
          } else {
            browser.go(offset);
          }
        },
      },
    },
  });

  const owns = (observed: Pop) =>
    !destroyed && pop === observed && readDesktopAttachment()?.token === observed.token;

  async function exchange(
    observed: Pop,
    next: () => Request,
    complete: (reply: Snapshot) => boolean = () => true,
  ) {
    let delay = 1000;
    while (owns(observed)) {
      let timeout = 0;
      try {
        const reply = await Promise.race([
          request(next(), observed.token),
          new Promise<never>((_, reject) => {
            timeout = window.setTimeout(
              () => reject(new Error("Atlas history reply timed out")),
              3000,
            );
          }),
        ]);
        if (!reply || complete(reply)) return reply;
      } catch (error) {
        if (delay === 1000 && owns(observed)) report(error);
      } finally {
        window.clearTimeout(timeout);
      }
      if (!owns(observed)) return;
      await new Promise((resolve) => window.setTimeout(resolve, delay));
      delay = Math.min(delay * 2, 8000);
    }
  }

  function receipt(observed: Pop) {
    return (observed.receipt ??= exchange(observed, () => ({ action: "status" })).then(
      (reply) => {
        if (reply?.traversal != null) return reply.traversal;
        // An ordinary pop, such as a fragment jump, has no native decision.
        if (owns(observed)) pop = undefined;
        return undefined;
      },
    ));
  }

  function matchesWalk(observed: Pop, entry: Entry) {
    return Boolean(
      walk &&
      walk.token === observed.token &&
      sameEntry(walk.source, observed.source) &&
      sameEntry(observed.destination, entry) &&
      entry.state.__TSR_index === walk.source.state.__TSR_index - 1 &&
      walk.expected(entry),
    );
  }

  function finish(observed: Pop, superseded = false) {
    if (observed.finish) {
      observed.finish.superseded ||= superseded;
      return;
    }
    const finish = { superseded };
    observed.finish = finish;
    void receipt(observed).then(async (id) => {
      if (id !== undefined) {
        await exchange(
          observed,
          () => ({ action: "finish", id, superseded: finish.superseded }),
          (reply) => reply.traversal !== id,
        );
      }
      if (!owns(observed)) return;
      pop = undefined;
      const entry = history.location;
      if (
        observed.afterFinish &&
        !finish.superseded &&
        sameEntry(observed.destination, entry)
      ) {
        walk = undefined;
        observed.afterFinish();
        return;
      }
      if (
        !walk ||
        finish.superseded ||
        !matchesWalk(observed, entry) ||
        entry.state.__TSR_index <= walk.target
      ) {
        walk = undefined;
        return;
      }
      walk.source = entry;
      macHistory.traverse("back");
    });
  }

  function capturePop() {
    const token = readDesktopAttachment()?.token;
    if (!token) return;
    const destination = browserEntry();
    if (returning) {
      const observed = returning;
      if (sameEntry(observed.source, destination)) {
        // Router's own listener consumes its ignore flag in this dispatch.
        queueMicrotask(() => {
          if (!owns(observed)) return;
          returning = undefined;
          const writes = deferredWrites.splice(0);
          for (const write of writes) {
            try {
              write();
            } catch (error) {
              report(error);
            }
          }
          // A queued write may now own the native item. Its commit and this
          // return pop both settle the same traversal, never a later one.
          finish(observed, !sameEntry(observed.source, browserEntry()));
        });
      }
      return;
    }
    const observed = { token, source: history.location, destination };
    if (walk && !matchesWalk(observed, destination)) walk = undefined;
    pop = observed;
    void receipt(observed);
  }

  window.addEventListener("popstate", capturePop, true);
  const unsubscribe = history.subscribe(({ action, location }) => {
    const observed = pop;
    if (action.type === "PUSH" || action.type === "REPLACE") {
      walk = undefined;
      queueMicrotask(() => {
        if (destroyed) return;
        history.flush();
        if (returning) return;
        if (
          observed &&
          owns(observed) &&
          !sameEntry(observed.destination, browserEntry())
        ) {
          finish(observed, true);
        } else {
          void request({ action: "status" }).catch(report);
        }
      });
    } else if (observed && !returning && sameEntry(observed.destination, location)) {
      finish(observed);
    }
  });

  const decisions = new WeakMap<Entry, Pop | null>();
  const block = history.block;
  history.block = ({ blockerFn, ...options }) =>
    block({
      ...options,
      async blockerFn(args) {
        if (args.action === "PUSH" || args.action === "REPLACE" || !attached) {
          return blockerFn(args);
        }
        let observed = decisions.get(args.nextLocation);
        if (observed === undefined) {
          observed = pop ?? null;
          decisions.set(args.nextLocation, observed);
        }
        if (!observed) return false;
        const current = () =>
          owns(observed) &&
          !observed.finish &&
          sameEntry(observed.source, history.location) &&
          sameEntry(observed.destination, args.nextLocation) &&
          sameEntry(observed.destination, browserEntry());
        if (
          !current() ||
          (await receipt(observed)) === undefined ||
          !current() ||
          !(await blockerFn(args)) ||
          !current()
        )
          return false;
        returning = observed;
        return true;
      },
    });

  const { push, replace } = history;
  history.push = (...args) => writeHistory(() => push(...args));
  history.replace = (...args) => writeHistory(() => replace(...args));
  // Public traversal must not arm Router's next-pop flags during a native move.
  const go = history.go;
  history.go = (...args) => {
    if (!pop) go(...args);
  };
  history.canGoBack = () => snapshot.back;
  history.back = () => {
    walk = undefined;
    macHistory.traverse("back");
  };
  history.forward = () => {
    walk = undefined;
    macHistory.traverse("forward");
  };
  contextualBack.set(history, {
    walk(target, expected) {
      const token = readDesktopAttachment()?.token;
      if (!token || pop || !snapshot.back) return;
      walk = { target, expected, source: history.location, token };
      macHistory.traverse("back");
    },
    afterFinish(onSettled) {
      if (!pop || returning || !sameEntry(history.location, pop.destination))
        return false;
      const prior = pop.afterFinish;
      pop.afterFinish = () => {
        prior?.();
        onSettled(history.location);
      };
      return true;
    },
  });

  const status = () => void request({ action: "status" }).catch(report);
  const attach = () => {
    const token = readDesktopAttachment()?.token;
    if (token === attached) return;
    attached = token;
    walk = undefined;
    pop = undefined;
    returning = undefined;
    deferredWrites.length = 0;
    publish(empty);
    status();
  };
  window.addEventListener("atlas-desktop-setup", attach);
  // The primary workspace document can attach before startup admits its render.
  window.addEventListener("atlas-opening-committed", status);
  attach();

  const destroy = history.destroy;
  history.destroy = () => {
    destroyed = true;
    walk = undefined;
    contextualBack.delete(history);
    unsubscribe();
    window.removeEventListener("popstate", capturePop, true);
    window.removeEventListener("atlas-desktop-setup", attach);
    window.removeEventListener("atlas-opening-committed", status);
    destroy();
  };
  return history;
}
