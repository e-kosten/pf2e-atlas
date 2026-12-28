import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it, vi } from "vitest";
import { AtlasApiError } from "../../api/atlasApi";
import { useReferenceGeneration } from "./useReferenceGeneration";
import {
  boundReferenceMeta,
  rejectReferenceGeneration,
  referenceQueryMeta,
  retireReferenceQueries,
} from "../queries/referenceQueries";

function deferred() {
  let resolve!: () => void;
  const promise = new Promise<void>((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

function setup() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  );
  const hook = renderHook(
    ({ token, active }) => useReferenceGeneration(token, active),
    { initialProps: { token: "criterion A", active: true }, wrapper },
  );
  return { ...hook, client };
}

describe("reference generation sessions", () => {
  it.each([null, "A"])(
    "rechecks the resolved workspace generation after a deferred submission from %s",
    async (generation) => {
      const { result, client } = setup();
      if (generation)
        act(() => result.current.adopt(result.current.capture(), generation));
      client.setQueryData(["readiness"], { artifact_generation: "B" });
      const prepare = deferred();
      let adoption!: Promise<void>;
      act(() => {
        adoption = result.current.applyGeneration("B", () => prepare.promise);
      });
      client.setQueryData(["readiness"], { artifact_generation: "C" });
      const visit = { queryKey: ["visit", "C"], meta: boundReferenceMeta("C") };
      await client.fetchQuery({ ...visit, queryFn: () => "current" });
      await act(async () => {
        prepare.resolve();
        await adoption;
      });
      expect(client.getQueryData(visit.queryKey)).toBe("current");
      expect(result.current.recovering).toBe(false);
      expect(result.current.generation).toBe(generation);
    },
  );

  it("cannot publish an obsolete default after waiting for cancellation", async () => {
    const { result, client } = setup();
    act(() => result.current.adopt(result.current.capture(), "A"));
    client.setQueryData(["readiness"], { artifact_generation: "B" });
    const cancellation = deferred();
    const started = deferred();
    const cancel = client.cancelQueries.bind(client);
    vi.spyOn(client, "cancelQueries").mockImplementationOnce(
      async (filters, options) => {
        await cancel(filters, options);
        started.resolve();
        await cancellation.promise;
      },
    );
    let pending!: Promise<void>;
    await act(async () => {
      pending = result.current.applyGeneration("B", () => {});
      await started.promise;
    });
    client.setQueryData(["readiness"], { artifact_generation: "C" });
    await act(async () => {
      cancellation.resolve();
      await pending;
    });
    expect(result.current.recovering).toBe(false);
    expect(result.current.generation).toBe("A");
  });

  it("adopts once, seeds the final query immediately and retires that seed before any observer mounts", async () => {
    const { result, client } = setup();
    const ticket = result.current.capture();
    const data = { artifact_generation: "A", rows: ["one"] };
    act(() => {
      result.current.adopt(ticket, "A", { queryKey: ["new-reference", "A"], data });
      result.current.adopt(ticket, "B", {
        queryKey: ["new-reference", "B"],
        data: { artifact_generation: "B" },
      });
    });
    expect(result.current.generation).toBe("A");
    expect(client.getQueryData(["new-reference", "A"])).toBe(data);
    expect(client.getQueryData(["new-reference", "B"])).toBeUndefined();
    await retireReferenceQueries(client);
    expect(client.getQueryData(["new-reference", "A"])).toBeUndefined();
  });

  it("binds a first workspace generation locally but retires references on replacement", async () => {
    const { result, client } = setup();
    const key = ["graph-visit", "A"];
    await client.fetchQuery({
      queryKey: key,
      meta: referenceQueryMeta,
      queryFn: () => "selection",
    });
    const apply = vi.fn();
    await act(async () => result.current.applyGeneration("A", apply));
    expect(result.current.generation).toBe("A");
    expect(result.current.epoch).toBe(0);
    expect(client.getQueryData(key)).toBe("selection");
    await act(async () => result.current.applyGeneration("B", apply));
    expect(result.current.generation).toBe("B");
    expect(result.current.epoch).toBe(1);
    expect(client.getQueryData(key)).toBeUndefined();
    expect(apply).toHaveBeenCalledTimes(2);
  });

  it("discards retired workspace defaults and a late first adoption after reset", async () => {
    const { result, client } = setup();
    client.setQueryData(["readiness"], { artifact_generation: "B" });
    expect(result.current.acceptsWorkspaceGeneration("A")).toBe(false);
    expect(result.current.acceptsWorkspaceGeneration("B")).toBe(true);

    const prepare = deferred();
    let initial!: Promise<void>;
    act(() => {
      initial = result.current.applyGeneration("B", () => prepare.promise);
      result.current.reset();
    });
    await act(async () => {
      prepare.resolve();
      await initial;
    });
    expect(result.current.generation).toBeNull();

    const obsolete = client.getQueryCache().build<unknown, unknown>(client, {
      queryKey: ["read", "B"],
      meta: boundReferenceMeta("B"),
    });
    rejectReferenceGeneration(
      client,
      new AtlasApiError(409, "Collection changed", {
        code: "artifact_generation_changed",
        message: "Collection changed",
        recoverable_action: "refresh_results",
      }),
      obsolete,
    );
    expect(result.current.acceptsWorkspaceGeneration("B")).toBe(false);
    act(() =>
      result.current.adopt(result.current.capture(), "B", {
        queryKey: ["late"],
        data: 1,
      }),
    );
    expect(result.current.generation).toBeNull();
    expect(client.getQueryData(["late"])).toBeUndefined();
  });

  it("rejects aborted and obsolete criteria tickets even when the original criterion becomes current again", () => {
    const { result, rerender, client } = setup();
    const ticket = result.current.capture();
    rerender({ token: "criterion B", active: true });
    rerender({ token: "criterion A", active: true });
    const controller = new AbortController();
    const aborted = result.current.capture(controller.signal);
    controller.abort();
    act(() => {
      result.current.adopt(ticket, "late", { queryKey: ["late"], data: 1 });
      result.current.adopt(aborted, "aborted", { queryKey: ["aborted"], data: 2 });
    });
    expect(result.current.generation).toBeNull();
    expect(client.getQueryData(["late"])).toBeUndefined();
    expect(client.getQueryData(["aborted"])).toBeUndefined();
  });

  it("fences suspended reads while completing recovery for the retained Search session", async () => {
    const { result, rerender } = setup();
    const ticket = result.current.capture();
    const prepare = deferred();
    let recovery!: Promise<void>;
    act(() => {
      recovery = result.current.refresh(() => prepare.promise);
    });
    rerender({ token: "criterion A", active: false });
    await act(async () => {
      prepare.resolve();
      await recovery;
    });
    expect(result.current.recovering).toBe(false);
    expect(result.current.epoch).toBe(1);
    rerender({ token: "criterion A", active: true });
    act(() => result.current.adopt(ticket, "late"));
    expect(result.current.generation).toBeNull();
    act(() => result.current.adopt(result.current.capture(), "B"));
    expect(result.current.generation).toBe("B");
  });

  it("does not complete an obsolete settings replacement into a closed and reopened picker", async () => {
    const { result, rerender, client } = setup();
    act(() => result.current.adopt(result.current.capture(), "prior generation"));
    const cancellation = deferred();
    const started = deferred();
    const cancel = client.cancelQueries.bind(client);
    vi.spyOn(client, "cancelQueries").mockImplementation(async (filters, options) => {
      await cancel(filters, options);
      started.resolve();
      await cancellation.promise;
    });
    let recovery!: Promise<void>;
    await act(async () => {
      recovery = result.current.applyGeneration("old replacement", () => {});
      await started.promise;
    });
    rerender({ token: "criterion A", active: false });
    act(() => result.current.reset());
    rerender({ token: "criterion A", active: true });
    act(() => {
      result.current.adopt(result.current.capture(), "new session", {
        queryKey: ["new-session", "new session"],
        data: "new content",
      });
    });
    await act(async () => {
      cancellation.resolve();
      await recovery;
    });
    expect(result.current.generation).toBe("new session");
    expect(result.current.epoch).toBe(1);
    expect(result.current.recovering).toBe(false);
    expect(client.getQueryData(["new-session", "new session"])).toBe("new content");
  });

  it("does not begin obsolete retirement when a picker resets during preparation", async () => {
    const { result, client } = setup();
    const prepare = deferred();
    const cancel = vi.spyOn(client, "cancelQueries");
    let recovery!: Promise<void>;
    act(() => {
      recovery = result.current.refresh(() => prepare.promise);
    });
    act(() => result.current.reset());
    await act(async () => {
      prepare.resolve();
      await recovery;
    });
    expect(cancel).not.toHaveBeenCalled();
    expect(result.current.epoch).toBe(1);
    expect(result.current.recovering).toBe(false);
  });

  it("keeps concurrent surface generations independent while a profile change only fences retrieval", async () => {
    const client = new QueryClient();
    const wrapper = ({ children }: { children: ReactNode }) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    );
    const { result, rerender } = renderHook(
      ({ profile }) => ({
        search: useReferenceGeneration(profile, true),
        picker: useReferenceGeneration("picker", true),
      }),
      { initialProps: { profile: "profile A" }, wrapper },
    );
    const old = result.current.search.capture();
    act(() => result.current.picker.adopt(result.current.picker.capture(), "B"));
    const cancel = vi.spyOn(client, "cancelQueries");
    client.setQueryData(["saved-list"], { draft: "keep" });
    rerender({ profile: "profile B" });
    act(() => result.current.search.adopt(old, "old profile"));
    expect(result.current.search.generation).toBeNull();
    act(() => result.current.search.adopt(result.current.search.capture(), "A"));
    expect(result.current.search.generation).toBe("A");
    expect(result.current.picker.generation).toBe("B");
    expect(client.getQueryData(["saved-list"])).toEqual({ draft: "keep" });
    expect(cancel).not.toHaveBeenCalled();
  });
});
