import { waitFor } from "@testing-library/react";
import { macHistoryEnabled } from "./desktopBridge";
import { createMacBrowserHistory, traverseContextualBack } from "./desktopMacHistory";

type Command = {
  action: "status" | "rollback" | "finish" | "go";
  id?: number;
  superseded?: boolean;
};

let history: ReturnType<typeof createMacBrowserHistory> | undefined;

afterEach(() => {
  history?.destroy();
  history = undefined;
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

function setup(
  onRequest: (command: Command) => boolean | void | Promise<boolean | void> = () =>
    undefined,
) {
  window.history.replaceState(null, "", "/search");
  vi.stubGlobal("__ATLAS_DESKTOP_SETUP__", { token: "test-workspace" });
  let traversal: number | null = null;
  const calls: Command[] = [];
  vi.stubGlobal("__TAURI__", {
    core: {
      async invoke(_name: string, { request }: { request: Command }) {
        calls.push(request);
        if ((await onRequest(request)) !== false && request.action === "finish") {
          if (request.id === traversal) traversal = null;
        }
        return { back: traversal === null, forward: traversal === null, traversal };
      },
    },
  });
  const routerHistory = createMacBrowserHistory();
  history = routerHistory;
  routerHistory.push("/lists");
  routerHistory.flush();
  function back(id = 1) {
    traversal = id;
    window.history.back();
  }
  return { routerHistory, calls, back };
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((ready) => {
    resolve = ready;
  });
  return { promise, resolve };
}

it("opts in only when the macOS host implements explicit rollback", () => {
  vi.stubGlobal("__ATLAS_MAC_HISTORY__", true);
  expect(macHistoryEnabled()).toBe(false);
  vi.stubGlobal("__ATLAS_MAC_HISTORY__", 2);
  expect(macHistoryEnabled()).toBe(true);
});

it("requests the exact native return after the blocker and retries a lost finish reply", async () => {
  const decision = deferred<boolean>();
  let lostStatus = false;
  let finishes = 0;
  const { routerHistory, calls, back } = setup((request) => {
    if (
      !lostStatus &&
      request.action === "status" &&
      window.location.pathname === "/search" &&
      routerHistory.location.pathname === "/lists"
    ) {
      lostStatus = true;
      throw new Error("status reply lost");
    }
    if (request.action === "rollback") window.history.forward();
    if (request.action === "finish" && ++finishes === 1) {
      throw new Error("finish reply lost");
    }
  });
  vi.spyOn(console, "error").mockImplementation(() => {});
  const guard = vi.fn(() => decision.promise);
  routerHistory.block({ blockerFn: guard });
  back(19);
  await waitFor(() => expect(guard).toHaveBeenCalledOnce(), { timeout: 2500 });
  expect(routerHistory.location.pathname).toBe("/lists");
  expect(calls.some(({ action }) => action === "rollback")).toBe(false);
  decision.resolve(true);
  await waitFor(() => expect(finishes).toBe(2), { timeout: 4500 });
  expect(lostStatus).toBe(true);
  expect(window.location.pathname).toBe("/lists");
  expect(routerHistory.location.pathname).toBe("/lists");
  expect(guard).toHaveBeenCalledOnce();
  expect(calls.filter(({ action }) => action !== "status")).toEqual([
    { action: "rollback", id: 19 },
    { action: "finish", id: 19, superseded: false },
    { action: "finish", id: 19, superseded: false },
  ]);
});

it("settles an allowed pop without requesting a rollback", async () => {
  const { routerHistory, back, calls } = setup();
  routerHistory.block({ blockerFn: () => false });
  back(7);
  await waitFor(() =>
    expect(calls).toContainEqual({
      action: "finish",
      id: 7,
      superseded: false,
    }),
  );
  expect(routerHistory.location.pathname).toBe("/search");
  expect(calls.some(({ action }) => action === "rollback")).toBe(false);
});

it("does not hold native history open for an ordinary fragment pop", async () => {
  const { routerHistory, calls } = setup();
  window.location.hash = "anchor";
  await waitFor(() => expect(routerHistory.location.href).toBe("/lists#anchor"));
  routerHistory.go(-1);
  await waitFor(() => expect(routerHistory.location.href).toBe("/lists"));
  expect(calls.every(({ action }) => action === "status")).toBe(true);
});

it("can roll back a native move to a fragment entry without Router state", async () => {
  const { routerHistory, calls, back } = setup((request) => {
    if (request.action === "rollback") window.history.forward();
  });
  window.location.hash = "anchor";
  await waitFor(() => expect(routerHistory.location.href).toBe("/lists#anchor"));
  routerHistory.push("/characters/saved");
  routerHistory.flush();

  const guard = vi.fn(() => true);
  routerHistory.block({ blockerFn: guard });
  back(4);
  await waitFor(() =>
    expect(calls).toContainEqual({ action: "finish", id: 4, superseded: false }),
  );
  expect(guard).toHaveBeenCalledOnce();
  expect(window.location.pathname).toBe("/characters/saved");
  expect(routerHistory.location.pathname).toBe("/characters/saved");
});

it("lets a committed save supersede the first blocker without starting another", async () => {
  const decision = deferred<boolean>();
  const { routerHistory, calls, back } = setup();
  const first = vi.fn(() => decision.promise);
  const second = vi.fn(() => true);
  routerHistory.block({
    blockerFn: ({ action }) => (action === "BACK" ? first() : false),
  });
  routerHistory.block({
    blockerFn: ({ action }) => (action === "BACK" ? second() : false),
  });
  back();
  await waitFor(() => expect(first).toHaveBeenCalledOnce());
  routerHistory.push("/characters/saved");
  await waitFor(() =>
    expect(calls).toContainEqual({
      action: "finish",
      id: 1,
      superseded: true,
    }),
  );
  const subscriber = vi.fn();
  routerHistory.subscribe(subscriber);
  decision.resolve(true);
  await waitFor(() => expect(subscriber).toHaveBeenCalledOnce());
  expect(second).not.toHaveBeenCalled();
  expect(routerHistory.location.pathname).toBe("/characters/saved");
  expect(window.location.pathname).toBe("/characters/saved");
  expect(calls.some(({ action }) => action === "rollback")).toBe(false);
});

it.each(["router", "browser"])(
  "writes a route queued through %s history after the actual return pop",
  async (entryPoint) => {
    const { routerHistory, calls, back } = setup();
    const unblock = routerHistory.block({
      blockerFn: ({ action }) => action === "BACK",
    });
    back();
    await waitFor(() => expect(calls).toContainEqual({ action: "rollback", id: 1 }));
    if (entryPoint === "router") {
      routerHistory.push("/characters/saved");
    } else {
      window.history.pushState(
        { __TSR_index: 2, __TSR_key: "saved" },
        "",
        "/characters/saved",
      );
    }
    expect(routerHistory.location.pathname).toBe("/lists");
    expect(window.location.pathname).toBe("/search");
    window.history.forward();
    await waitFor(() => {
      expect(window.location.pathname).toBe("/characters/saved");
      expect(routerHistory.location.pathname).toBe("/characters/saved");
      expect(calls.some(({ action }) => action === "finish")).toBe(true);
    });
    unblock();
    routerHistory.go(-1);
    await waitFor(() => expect(routerHistory.location.pathname).toBe("/lists"));
    expect(calls.filter(({ action }) => action === "rollback")).toHaveLength(1);
  },
);

it("waits for the native finish acknowledgement before continuing a named return", async () => {
  const acknowledge = deferred<boolean>();
  let moves = 0;
  const { routerHistory, back, calls } = setup((request) => {
    if (request.action === "go") back(++moves);
    if (request.action === "finish" && request.id === 1) return acknowledge.promise;
  });
  routerHistory.push("/lists", {
    atlasContextualSteps: [{ owner: "reader", id: "nested", index: 2 }],
  });
  routerHistory.flush();
  await waitFor(() => expect(routerHistory.canGoBack()).toBe(true));

  traverseContextualBack(routerHistory, 0, (entry) =>
    entry.state.__TSR_index === 1 ? entry.href === "/lists" : entry.href === "/search",
  );
  await waitFor(() =>
    expect(calls).toContainEqual({
      action: "finish",
      id: 1,
      superseded: false,
    }),
  );
  expect(routerHistory.location.state.__TSR_index).toBe(1);
  expect(moves).toBe(1);
  expect(routerHistory.canGoBack()).toBe(false);

  acknowledge.resolve(true);
  await waitFor(() => expect(routerHistory.location.href).toBe("/search"));
  expect(moves).toBe(2);
});

it("stops a named return at the last committed view when the next traversal is blocked", async () => {
  let moves = 0;
  const { routerHistory, back, calls } = setup((request) => {
    if (request.action === "go") back(++moves);
    if (request.action === "rollback") window.history.forward();
  });
  routerHistory.push("/lists", {
    atlasContextualSteps: [{ owner: "reader", id: "nested", index: 2 }],
  });
  routerHistory.flush();
  await waitFor(() => expect(routerHistory.canGoBack()).toBe(true));
  routerHistory.block({
    blockerFn: ({ nextLocation }) => nextLocation.href === "/search",
  });

  traverseContextualBack(routerHistory, 0, () => true);
  await waitFor(() =>
    expect(calls).toContainEqual({
      action: "finish",
      id: 2,
      superseded: false,
    }),
  );
  expect(routerHistory.location.state.__TSR_index).toBe(1);
  expect(window.location.pathname).toBe("/lists");
  expect(moves).toBe(2);
});
