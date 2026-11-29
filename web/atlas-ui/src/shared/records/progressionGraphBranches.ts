import { useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ProgressionView } from "../../generated/atlas";
import {
  addRequirements,
  appendDependentPage,
  canvasProgression,
  copyGraph,
  revealDependents,
  seedDependents,
  type GraphDirection,
  type GraphModel,
} from "./progressionGraphModel";
import { progressionQuery } from "./progressionReads";

const directions: readonly GraphDirection[] = ["up", "down"];
const limit = 3;

type BranchRead = ReturnType<typeof progressionQuery>;
type BranchState =
  | { status: "ready"; graph: GraphModel }
  | { status: "exhausted"; graph: GraphModel }
  | { status: "checking"; read: BranchRead }
  | { status: "failed"; read: BranchRead; error: unknown };

function relationKey({
  source,
  target,
  alternative,
}: {
  source: string;
  target: string;
  alternative: boolean;
}) {
  return JSON.stringify([source, target, alternative]);
}

function visibleAddition(
  before: ReturnType<typeof canvasProgression>,
  graph: GraphModel,
) {
  const after = canvasProgression(graph);
  if ([...after.items.keys()].some((id) => !before.items.has(id))) return true;
  const oldEdges = new Set([...before.relations.values()].map(relationKey));
  return [...after.relations.values()].some((edge) => !oldEdges.has(relationKey(edge)));
}

export function scanGraphBranch(
  source: GraphModel,
  id: string,
  direction: GraphDirection,
  lookup: (offset?: number) => ProgressionView | undefined,
): { graph: GraphModel; added: number } | { offset?: number } {
  let graph = source;
  if (direction === "up") {
    if (source.requirements.has(id)) return { graph, added: 0 };
    const overview = lookup();
    if (!overview) return {};
    graph = copyGraph(source);
    addRequirements(graph, id, overview.prerequisites);
    return { graph, added: Number(visibleAddition(canvasProgression(source), graph)) };
  }

  graph = copyGraph(source);
  if (!graph.dependents.has(id)) {
    const overview = lookup();
    if (!overview) return {};
    seedDependents(graph, id, overview.required_by);
  }
  let added = 0;
  const offsets = new Set<number>();
  while (added < limit) {
    const neighbors = graph.dependents.get(id)!;
    if (neighbors.shown === neighbors.entries.length) {
      const offset = neighbors.nextOffset;
      if (offset == null || offsets.has(offset)) break;
      const page = lookup(offset);
      if (!page) return added ? { graph, added } : { offset };
      offsets.add(offset);
      appendDependentPage(graph, id, page.required_by);
      continue;
    }
    const candidate = copyGraph(graph);
    revealDependents(candidate, id, 1);
    if (visibleAddition(canvasProgression(graph), candidate)) {
      graph = candidate;
      added += 1;
    } else {
      // Consume the cursor without keeping a speculative invisible relationship.
      graph.dependents.set(id, candidate.dependents.get(id)!);
    }
  }
  return { graph, added };
}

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
      if (inFlight.current.size >= limit) break;
      if (!inFlight.current.has(key)) load(read);
    }
  }, [reads, load]);

  return {
    branches,
    inspector,
    scan,
    retry: load,
  };
}
