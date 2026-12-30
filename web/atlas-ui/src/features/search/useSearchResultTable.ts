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
  tableLayout: boolean;
  active: boolean;
  setShowTable: (show: boolean) => void;
  rows?: ReadonlyMap<string, SearchTableRow>;
  loading: boolean;
  error: unknown;
  retry: () => void;
};

export function useSearchResultTable({
  spellOffer,
  active = true,
  offeredKind,
  confirmedKind,
  page,
  epoch,
}: {
  spellOffer?: import("../../generated/atlas").SpellSearchScope;
  active?: boolean;
  offeredKind: SearchTableKind | null;
  // Undefined means the current filter has not been verified against this page.
  confirmedKind: SearchTableKind | null | undefined;
  page: SearchResultsPage | undefined;
  epoch: number;
}): SearchResultTableState | undefined {
  const [preferredKind, setPreferredKind] = useState<SearchTableKind | null>(null);
  const [establishedKind, setEstablishedKind] = useState<SearchTableKind | null>(null);
  const eligible = confirmedKind === undefined || confirmedKind === preferredKind;
  if (preferredKind && !eligible) {
    setPreferredKind(null);
    setEstablishedKind(null);
  }

  const pageRows = page?.rows.some((row) => row.journal_page) ?? false;
  const requested =
    !pageRows && active && preferredKind !== null && preferredKind === offeredKind;
  const generation = requested ? page?.artifact_generation : undefined;
  const keys = generation ? page?.rows.map((row) => row.record.record_key) : undefined;
  const queryKey = [
    "search-table",
    epoch,
    generation,
    offeredKind,
    keys,
    spellOffer,
  ] as const;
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
          spell_offer: spellOffer,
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

  const ready =
    requested &&
    (table.data !== undefined ||
      (confirmedKind === offeredKind && page?.page.total === 0));
  if (ready && establishedKind !== preferredKind) setEstablishedKind(preferredKind);
  const tableLayout =
    !pageRows &&
    eligible &&
    preferredKind !== null &&
    (ready || establishedKind === preferredKind);

  if (pageRows || (!offeredKind && !tableLayout)) return undefined;
  return {
    showTable: requested || tableLayout,
    tableLayout,
    active,
    setShowTable: (show) => {
      setPreferredKind(show ? offeredKind : null);
      if (!show) setEstablishedKind(null);
    },
    rows: requested ? table.data : undefined,
    loading: enabled && table.isPending,
    error: enabled ? table.error : null,
    retry: () => {
      if (enabled) void table.refetch();
    },
  };
}
