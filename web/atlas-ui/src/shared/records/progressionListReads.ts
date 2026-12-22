import { createContext, useContext, useEffect } from "react";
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
) {
  const enqueue = useContext(ListReads);
  const client = useQueryClient();
  const active = useDesktopTab()?.active !== false;
  const hash = hashKey(key);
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
