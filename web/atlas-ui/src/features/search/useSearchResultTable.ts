import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { searchTable } from "../../api/atlasApi";
import type {
  SearchResultsPage,
  SearchTableKind,
  SearchTableRow,
} from "../../generated/atlas";
import { referenceQueryMeta } from "../../shared/queries/referenceQueries";
import { useReferenceQueryRetirement } from "../../shared/queries/useReferenceQueryRetirement";
import { assertSearchIdentity } from "../../shared/search/searchIdentity";

export type SearchResultTableState = {
  showTable: boolean;
  setShowTable: (show: boolean) => void;
  rows?: ReadonlyMap<string, SearchTableRow>;
  loading: boolean;
  error: unknown;
  retry: () => void;
};

export function useSearchResultTable({
  offeredKind,
  confirmedKind,
  page,
  epoch,
}: {
  offeredKind: SearchTableKind | null;
  // Undefined means the current filter has not been verified against this page.
  confirmedKind: SearchTableKind | null | undefined;
  page: SearchResultsPage | undefined;
  epoch: number;
}): SearchResultTableState | undefined {
  const [preferredKind, setPreferredKind] = useState<SearchTableKind | null>(null);
  if (preferredKind && confirmedKind !== undefined && preferredKind !== confirmedKind)
    setPreferredKind(null);

  const showTable = preferredKind !== null && preferredKind === offeredKind;
  const generation = showTable ? page?.artifact_generation : undefined;
  const keys = generation ? page?.rows.map((row) => row.record.record_key) : undefined;
  const queryKey = ["search-table", epoch, generation, offeredKind, keys] as const;
  const enabled = Boolean(
    generation && keys?.length && offeredKind && confirmedKind === offeredKind,
  );
  const table = useQuery({
    queryKey,
    meta: referenceQueryMeta,
    enabled,
    retry: false,
    staleTime: Infinity,
    queryFn: async ({ signal }) => {
      if (!generation || !offeredKind || !keys?.length)
        throw new Error("Search results are unavailable");
      const answer = await searchTable(
        {
          table_kind: offeredKind,
          record_keys: keys,
          expected_artifact_generation: generation,
        },
        signal,
      );
      assertSearchIdentity(answer, undefined, generation);
      const expected = new Set(keys);
      const rows = new Map<string, SearchTableRow>();
      for (const row of answer.rows) {
        if (!expected.delete(row.record_key) || row.facts.kind !== offeredKind)
          throw new Error("The table does not match these search results");
        rows.set(row.record_key, row);
      }
      if (answer.table_kind !== offeredKind || expected.size)
        throw new Error("The table does not match these search results");
      return rows;
    },
  });
  useReferenceQueryRetirement(queryKey);

  if (!offeredKind) return undefined;
  return {
    showTable,
    setShowTable: (show) => setPreferredKind(show ? offeredKind : null),
    rows: showTable ? table.data : undefined,
    loading: enabled && table.isPending,
    error: enabled ? table.error : null,
    retry: () => {
      if (enabled) void table.refetch();
    },
  };
}
