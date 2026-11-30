import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ProgressionView, RecordNavigationView } from "../../generated/atlas";
import {
  scanGraphBranch,
  type GraphDirection,
  type GraphModel,
} from "./progressionGraphModel";
import { progressionQuery } from "./progressionReads";

const directions: readonly GraphDirection[] = ["up", "down"];
const concurrentReads = 3;

type BranchRead = ReturnType<typeof progressionQuery>;
type BranchState =
  | { status: "ready"; graph: GraphModel }
  | { status: "exhausted"; graph: GraphModel }
  | { status: "checking"; read: BranchRead }
  | { status: "failed"; read: BranchRead; error: unknown };

export function useGraphBranches(
  graph: GraphModel | undefined,
  selected: string,
  visible: string[],
  generation: string,
) {
  const client = useQueryClient();
  const inFlight = useRef(new Set<string>());
  const live = useRef(false);
  const [version, refresh] = useState(0);

  useEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);

  const scan = useMemo(
    () =>
      (source: GraphModel, id: string, direction: GraphDirection): BranchState => {
        const navigation = source.items.get(id)?.navigation;
        if (!navigation) return { status: "exhausted", graph: source };
        const result = scanGraphBranch(source, id, direction, (offset) =>
          client.getQueryData(
            progressionQuery(navigation, generation, offset).queryKey,
          ),
        );
        if ("graph" in result)
          return { status: result.added ? "ready" : "exhausted", graph: result.graph };
        const read = progressionQuery(navigation, generation, result.offset);
        const query = client.getQueryState(read.queryKey);
        return query?.status === "error"
          ? { status: "failed", read, error: query.error }
          : { status: "checking", read };
      },
    [client, generation],
  );

  const { branches, inspector, reads } = useMemo(() => {
    // Each settled read can establish the next page or a confirmed action.
    const branches = new Map<string, Set<GraphDirection>>();
    const inspector = new Map<GraphDirection, BranchState>();
    const reads = new Map<string, BranchRead>();
    if (graph) {
      const priority = new Set([selected, ...visible]);
      for (const id of new Set([...priority, ...graph.items.keys()])) {
        if (!graph.items.get(id)?.navigation) continue;
        for (const direction of directions) {
          const branch = scan(graph, id, direction);
          if (id === selected) inspector.set(direction, branch);
          if (branch.status === "ready") {
            const actions = branches.get(id) ?? new Set();
            actions.add(direction);
            branches.set(id, actions);
          }
          if (branch.status !== "checking" || !priority.has(id)) continue;
          reads.set(JSON.stringify(branch.read.queryKey), branch.read);
        }
      }
    }
    return { branches, inspector, reads, version };
  }, [graph, scan, selected, version, visible]);

  const load = useCallback(
    (read: BranchRead) => {
      const key = JSON.stringify(read.queryKey);
      if (inFlight.current.has(key)) return;
      inFlight.current.add(key);
      void client
        .fetchQuery(read)
        .catch(() => undefined)
        .finally(() => {
          inFlight.current.delete(key);
          if (live.current) refresh((value) => value + 1);
        });
    },
    [client],
  );

  useEffect(() => {
    for (const [key, read] of reads) {
      if (inFlight.current.size >= concurrentReads) break;
      if (!inFlight.current.has(key)) load(read);
    }
  }, [reads, load]);

  async function readDirect(
    navigation: RecordNavigationView,
    isCurrent: () => boolean,
  ) {
    const pages = new Map<number | undefined, ProgressionView>();
    let offset: number | undefined;
    while (isCurrent()) {
      const page = await client.fetchQuery(
        progressionQuery(navigation, generation, offset),
      );
      pages.set(offset, page);
      const next = page.required_by.next_offset;
      if (next == null) return pages;
      if (next <= (offset ?? 0))
        throw new Error("Invalid dependent page continuation.");
      offset = next;
    }
  }

  return {
    branches,
    inspector,
    scan,
    retry: load,
    readDirect,
  };
}
