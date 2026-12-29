import type { ProgressionTarget } from "../../app/progressionLocation";
import { useCompleteList } from "./progressionListReads";
import {
  useInfiniteQuery,
  useQueryClient,
  type QueryKey,
  type UseInfiniteQueryResult,
} from "@tanstack/react-query";
import type {
  ProgressionAccessPageView,
  ProgressionPoolId,
  ProgressionPageView,
  RecordNavigationView,
} from "../../generated/atlas";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import {
  optionPagesQuery,
  progressionResultsQuery,
  progressionAccessQuery,
  progressionConnectionsQuery,
  type ConnectionRead,
} from "./recordExploreQueries";

type PageScope = { generation: string; visitScope?: string };

function pageStatus<T>(key: QueryKey, query: UseInfiniteQueryResult<T>) {
  return {
    pagesKey: JSON.stringify(key),
    query,
    partial: !!(query.hasNextPage || query.error || query.isFetching),
    retry: () =>
      void (query.isFetchNextPageError ? query.fetchNextPage() : query.refetch()),
  };
}

export function useConnectionRead(
  read: ConnectionRead,
  selection: RecordNavigationView,
  context: PageScope,
) {
  const options = progressionConnectionsQuery(
    useQueryClient(),
    selection.record_key,
    context.generation,
    read.direction,
    read.scope,
    context.visitScope,
  );
  const query = useInfiniteQuery({ ...options, enabled: read.enabled });
  useCompleteList(options.queryKey, query, read.enabled);
  const retired = isArtifactGenerationChanged(query.error);
  return {
    read,
    ...pageStatus(options.queryKey, query),
    retired,
    pages: retired ? undefined : query.data?.pages,
  };
}

export function useAccessPages(
  selection: RecordNavigationView,
  context: PageScope,
  pool: ProgressionPoolId | "ancestry_routes" | undefined,
  initialPage?: ProgressionAccessPageView,
) {
  const options = progressionAccessQuery(
    selection.record_key,
    context.generation,
    pool,
    false,
    context.visitScope,
  );
  const query = useInfiniteQuery({
    ...options,
    initialData: initialPage
      ? {
          pages: [
            {
              page: initialPage,
              queryKey: options.queryKey,
            },
          ],
          pageParams: [0],
        }
      : undefined,
  });
  useCompleteList(options.queryKey, query);
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const entries = pages?.flatMap(({ page }) => page.entries) ?? [];
  return { ...pageStatus(options.queryKey, query), entries, loaded: !!pages };
}

export function useDependentPages(
  selection: RecordNavigationView,
  context: PageScope,
  initialPage?: ProgressionPageView,
) {
  const { generation } = context;
  const read = {
    kind: "required_by",
  } as const;
  const options = progressionResultsQuery(
    selection.record_key,
    generation,
    read,
    context.visitScope,
  );
  const query = useInfiniteQuery({
    ...options,
    initialData: initialPage
      ? {
          pages: [
            {
              page: initialPage,
            },
          ],
          pageParams: [0],
        }
      : undefined,
    staleTime: Infinity,
    retry: false,
  });
  useCompleteList(options.queryKey, query);
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const entries = pages?.flatMap(({ page }) => page.entries) ?? [];
  return { ...pageStatus(options.queryKey, query), entries };
}

export function useOptionPages(
  owner: ProgressionTarget,
  generation: string,
  first: ProgressionAccessPageView,
  provider?: string,
) {
  const read = optionPagesQuery(owner, generation, owner.visit_scope, first, provider);
  const query = useInfiniteQuery(read);
  useCompleteList(read.queryKey, query);
  const rows = isArtifactGenerationChanged(query.error)
    ? []
    : query.data.pages.flatMap((page) => page.entries);
  // The initial page comes from the subject. This query retries continuations only.
  return {
    ...pageStatus(read.queryKey, query),
    rows,
    retry: () => void query.fetchNextPage(),
  };
}
