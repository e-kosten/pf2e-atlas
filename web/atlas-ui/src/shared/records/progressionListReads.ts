import { createContext, useContext, useEffect, useLayoutEffect } from "react";
import {
  hashKey,
  useQueryClient,
  type QueryKey,
  type UseInfiniteQueryResult,
} from "@tanstack/react-query";
import { useDesktopTab } from "../../app/DesktopTabContext";

// Pages and errors stay in Query. This queue orders only the mounted List's
// continuation requests, so one large pool cannot block its sibling sections.
export function createListReads() {
  type Read = () => Promise<unknown> | undefined;
  const waiting = new Map<string, Set<Read>>();
  let active = 0;
  function drain() {
    while (active < 2 && waiting.size) {
      const first = waiting.entries().next().value;
      if (!first) return;
      const [key, observers] = first;
      waiting.delete(key);
      let request: Promise<unknown> | undefined;
      for (const read of observers) {
        request = read();
        if (request) break;
      }
      if (!request) continue;
      active++;
      void request.finally(() => {
        active--;
        drain();
      });
    }
  }
  return (key: string, read: Read) => {
    const observers = waiting.get(key) ?? new Set<Read>();
    observers.add(read);
    waiting.set(key, observers);
    drain();
    return () => {
      observers.delete(read);
      if (!observers.size && waiting.get(key) === observers) waiting.delete(key);
    };
  };
}

// First pages can change the order and width of the entire reading pane.
// Report only missing initial data. A continuation or refresh should never
// take an already readable page away.
export const FirstListPage = createContext<(() => () => void) | null>(null);
export function useFirstListPage(pending: boolean) {
  const register = useContext(FirstListPage);
  useLayoutEffect(() => (pending ? register?.() : undefined), [pending, register]);
}

export const ListReads = createContext<ReturnType<typeof createListReads> | null>(null);

export function useCompleteList(
  key: QueryKey,
  {
    data,
    hasNextPage,
    isFetching,
    isPlaceholderData,
    error,
    fetchNextPage,
  }: Pick<
    UseInfiniteQueryResult<unknown>,
    | "data"
    | "hasNextPage"
    | "isFetching"
    | "isPlaceholderData"
    | "error"
    | "fetchNextPage"
  >,
  enabled = true,
) {
  const enqueue = useContext(ListReads);
  const client = useQueryClient();
  const active = useDesktopTab()?.active !== false && enabled;
  const hash = hashKey(key);
  useFirstListPage(active && !data && !error);
  useEffect(() => {
    if (!active || !enqueue || !hasNextPage || isFetching || isPlaceholderData || error)
      return;
    return enqueue(hash, () => {
      const state = client.getQueryCache().get(hash)?.state;
      if (state?.fetchStatus !== "idle" || state.error || state.data !== data) return;
      return fetchNextPage({ cancelRefetch: false });
    });
  }, [
    active,
    client,
    data,
    enqueue,
    error,
    fetchNextPage,
    hasNextPage,
    hash,
    isFetching,
    isPlaceholderData,
  ]);
}
