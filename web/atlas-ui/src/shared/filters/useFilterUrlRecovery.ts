import { useRouter } from "@tanstack/react-router";
import { useEffect, useRef } from "react";
import { encodeOffer, DEFAULT_SEARCH_STATE, type SearchFormState } from "./searchState";

export const FILTER_URL_RESET_NOTICE =
  "This link couldn’t be restored. Search has been reset.";

/** Recover only failed transport restoration, never a backend or retrieval error. */
export function useFilterUrlRecovery(
  search: SearchFormState,
  onRecovered?: (search: SearchFormState) => void,
) {
  const atlasRouter = useRouter();
  const handled = useRef(false);
  useEffect(() => {
    if (!search.filterWasReset) {
      handled.current = false;
      return;
    }
    if (handled.current) return;
    handled.current = true;
    void atlasRouter
      .navigate({
        to: "/search",
        search: search.spellOffer ? { offer: encodeOffer(search.spellOffer) } : {},
        replace: true,
        resetScroll: false,
        state: (state) => ({
          ...state,
          atlasSearchReset: crypto.randomUUID(),
          atlasSearchBrowseSort: undefined,
          atlasFilterResetNotice: true,
        }),
      })
      .then(() =>
        onRecovered?.({ ...DEFAULT_SEARCH_STATE, spellOffer: search.spellOffer }),
      );
  }, [search, onRecovered, atlasRouter]);
}
