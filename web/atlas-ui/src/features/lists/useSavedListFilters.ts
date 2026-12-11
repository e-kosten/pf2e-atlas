import type { filterSavedList } from "../../api/atlasApi";
import { useEffect, useMemo, useState } from "react";
import {
  buildFilter,
  buildSavedListFilterDiscoveryContext,
  type SearchFormState,
} from "../../shared/filters/searchState";
import { useFilterDiscovery } from "../../shared/filters/useFilterDiscovery";
import { useSearchProfile } from "../../shared/search/SearchProfileContext";
import { searchExecution } from "../../shared/search/searchExecution";

const LIST_SEARCH_REQUEST_DEBOUNCE_MS = 300;

export function useSavedListFilterDiscovery(
  listRef: string,
  filters: SearchFormState,
  enabled = true,
) {
  const profile = useSearchProfile();
  const execution = searchExecution(profile, "list_records");
  const context = useMemo(
    () => ({
      ...buildSavedListFilterDiscoveryContext(listRef, filters),
      search_profile: execution.profile,
    }),
    [listRef, filters, execution.profile],
  );
  const discovery = useFilterDiscovery({
    context,
    enabled: enabled && !filters.filterWasReset,
    queryKeyPrefix: ["saved-list-filter-discovery", listRef],
    vocabularyScope: { kind: "saved_list", list_ref: listRef },
  });
  return {
    ...discovery,
    filterCountsEnabled: enabled && execution.ready,
  };
}

function listSearchQuery(filters: SearchFormState): string | undefined {
  const query = filters.query.trim();
  return filters.mode === "text_search" && query.length > 0 ? query : undefined;
}

export function savedListFilterRequest(
  filters: SearchFormState,
): Parameters<typeof filterSavedList>[1] {
  const query = listSearchQuery(filters);
  const filter = buildFilter(filters);
  return {
    ...(filters.sort ? { sort: filters.sort } : {}),
    ...(query ? { query } : {}),
    ...(filter ? { filter } : {}),
  };
}

export function useDebouncedSearchFilters(filters: SearchFormState): SearchFormState {
  const [activeFilters, setActiveFilters] = useState(filters);

  useEffect(() => {
    const timeout = window.setTimeout(() => {
      setActiveFilters(filters);
    }, LIST_SEARCH_REQUEST_DEBOUNCE_MS);
    return () => window.clearTimeout(timeout);
  }, [filters]);

  return activeFilters;
}
