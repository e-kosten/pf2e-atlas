import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { expect, it, vi } from "vitest";
import { invalidateSavedListQueries } from "./savedListQueries";

function deferredRead() {
  let release!: (rows: string[]) => void;
  const pending = new Promise<string[]>((resolve) => {
    release = resolve;
  });
  const queryFn = vi
    .fn<() => Promise<string[]>>()
    .mockReturnValueOnce(pending)
    .mockResolvedValue(["A", "B"]);
  return { release, queryFn };
}

it("restarts an uncached list read after Add without disturbing placeholders or other lists", async () => {
  const client = new QueryClient();
  const read = deferredRead();
  const queryKey = ["saved-list", "research", { sort: "name" }];
  const observer = new QueryObserver(client, {
    queryKey,
    queryFn: read.queryFn,
    placeholderData: ["A"],
  });
  const other = deferredRead();
  const unrelated = client.fetchQuery({
    queryKey: ["saved-list", "another", {}],
    queryFn: other.queryFn,
  });
  const stop = observer.subscribe(() => {});
  try {
    expect(observer.getCurrentResult().isPlaceholderData).toBe(true);
    const invalidate = invalidateSavedListQueries(client, ["research", "list_key"]);
    expect(observer.getCurrentResult().data).toEqual(["A"]);
    read.release(["A"]);
    other.release(["unrelated"]);
    await invalidate;
    expect(await unrelated).toEqual(["unrelated"]);
    expect(read.queryFn).toHaveBeenCalledTimes(2);
    expect(observer.getCurrentResult().data).toEqual(["A", "B"]);
    expect(client.getQueryState(queryKey)?.isInvalidated).toBe(false);
  } finally {
    stop();
    client.clear();
  }
});

it.each([
  ["directory", ["saved-lists"]],
  ["archive directory", ["saved-lists", "all"]],
  ["membership", ["saved-list", "list_key", {}]],
  ["header", ["saved-list-header", "research"]],
  ["entry note", ["saved-list-item-note", "list_key", "A"]],
  ["discovery", ["saved-list-filter-discovery", "research"]],
  ["vocabulary", ["filter-vocabulary", { kind: "saved_list", list_ref: "research" }]],
] as const)(
  "keeps an inactive %s stale when an earlier refetch resolves after a write",
  async (_, queryKey) => {
    const client = new QueryClient();
    const { release, queryFn } = deferredRead();
    client.setQueryData(queryKey, ["cached"]);
    const observer = new QueryObserver(client, {
      queryKey,
      queryFn,
      staleTime: Infinity,
    });
    const unmount = observer.subscribe(() => {});
    const request = observer.refetch();
    unmount();
    await invalidateSavedListQueries(client, ["research", "list_key"]);
    release(["A"]);
    await request;
    expect(client.getQueryState(queryKey)?.isInvalidated).toBe(true);
    expect(client.getQueryData(queryKey)).toEqual(["cached"]);
    const stop = observer.subscribe(() => {});
    try {
      await vi.waitFor(() =>
        expect(observer.getCurrentResult().data).toEqual(["A", "B"]),
      );
      expect(queryFn).toHaveBeenCalledTimes(2);
    } finally {
      stop();
      client.clear();
    }
  },
);
