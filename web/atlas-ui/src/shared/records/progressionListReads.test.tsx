import {
  QueryClient,
  QueryClientProvider,
  useInfiniteQuery,
} from "@tanstack/react-query";
import { act, render, waitFor } from "@testing-library/react";
import { DesktopTabContext } from "../../app/DesktopTabContext";
import { ProgressionListLayout } from "./ProgressionListLayout";
import {
  createListReads,
  ListReads,
  useCompleteList,
  useFirstListPage,
} from "./progressionListReads";

function deferred() {
  let release!: () => void;
  const promise = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { promise, release };
}

it("bounds concurrent continuations, drops withdrawn work and lets other sections go first", async () => {
  const enqueue = createListReads();
  const first = deferred();
  const second = deferred();
  const order: string[] = [];
  function queue(name: string, result: Promise<void>) {
    return enqueue(name, () => {
      order.push(name);
      return result;
    });
  }
  queue("providers", first.promise);
  queue("pools", second.promise);
  const close = queue("nested", Promise.resolve());
  queue("grants", Promise.resolve());
  close();
  expect(order).toEqual(["providers", "pools"]);
  first.release();
  await first.promise;
  queue("providers", Promise.resolve());
  second.release();
  await waitFor(() =>
    expect(order).toEqual(["providers", "pools", "grants", "providers"]),
  );
});

it("keeps a queued shared branch when just one of its observers closes", async () => {
  const queue = createListReads();
  const gate = deferred();
  queue("one", () => gate.promise);
  queue("two", () => gate.promise);
  const read = vi.fn(async () => undefined);
  const withdrawn = vi.fn(async () => undefined);
  queue("shared", read);
  const close = queue("shared", withdrawn);
  close();
  expect(read).not.toHaveBeenCalled();
  gate.release();
  await waitFor(() => expect(read).toHaveBeenCalledTimes(1));
  expect(withdrawn).not.toHaveBeenCalled();
});

it("resumes a shared List query only on activation and never duplicates a continuation", async () => {
  const client = new QueryClient();
  const enqueue = createListReads();
  const queries: number[] = [];
  const held = deferred();
  const queryKey = ["connections", "generation", "subject", "incoming"];
  function Stream() {
    const query = useInfiniteQuery({
      queryKey,
      initialPageParam: 0,
      queryFn: async ({ pageParam }) => {
        queries.push(pageParam);
        if (pageParam === 100) await held.promise;
        return { next: pageParam < 200 ? pageParam + 100 : undefined };
      },
      getNextPageParam: (page) => page.next,
      staleTime: Infinity,
    });
    useCompleteList(queryKey, query);
    return <span>{query.data?.pages.length}</span>;
  }
  function tree(active: boolean) {
    return (
      <QueryClientProvider client={client}>
        <DesktopTabContext
          value={{
            id: "subject",
            active,
            activation: 1,
            panel: () => document.body,
            title: vi.fn(),
            theme: vi.fn(),
            guard: vi.fn(),
          }}
        >
          <ListReads value={enqueue}>
            <Stream />
            <Stream />
          </ListReads>
        </DesktopTabContext>
      </QueryClientProvider>
    );
  }
  const view = render(tree(true));
  try {
    await waitFor(() => expect(queries).toEqual([0, 100]));
    view.rerender(tree(false));
    held.release();
    await waitFor(() => expect(view.getAllByText("2")).toHaveLength(2));
    expect(queries).toEqual([0, 100]);
    view.rerender(tree(true));
    await waitFor(() => expect(view.getAllByText("3")).toHaveLength(2));
    expect(queries).toEqual([0, 100, 200]);
  } finally {
    held.release();
    view.unmount();
    client.clear();
  }
});

it("coordinates missing first pages once and releases slow sections without blanking a prepared view", () => {
  vi.useFakeTimers();
  try {
    const client = new QueryClient();
    const overview = ["overview"];
    function Read({ pending }: { pending: boolean }) {
      useFirstListPage(pending);
      return null;
    }
    function view(visit: string, pending: boolean) {
      return (
        <QueryClientProvider client={client}>
          <ProgressionListLayout
            key={visit}
            queryKey={["list"]}
            initialQuery={overview}
          >
            <Read pending={pending} />
            <Read pending={pending} />
          </ProgressionListLayout>
        </QueryClientProvider>
      );
    }
    const { container, rerender } = render(view("cold", true));
    const busy = () =>
      container.querySelector(".progression-list-layout")?.getAttribute("aria-busy");
    expect(busy()).toBe("true");
    rerender(view("cold", false));
    expect(busy()).toBeNull();
    rerender(view("cold", true));
    expect(busy()).toBeNull();
    rerender(view("slow", true));
    act(() => vi.advanceTimersByTime(499));
    expect(busy()).toBe("true");
    act(() => vi.advanceTimersByTime(1));
    expect(busy()).toBeNull();
    client.setQueryData(overview, { loaded: true });
    rerender(view("prepared", true));
    expect(busy()).toBeNull();
  } finally {
    vi.useRealTimers();
  }
});
