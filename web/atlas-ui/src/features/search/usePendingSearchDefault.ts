import { useLayoutEffect, useRef, useState } from "react";
import { useAtlasRouter } from "../../app/router";
import { searchPage } from "../../app/routeSearch";
import { currentSearchLocation } from "../../app/searchLocation";
import { resolveSubmissionProfile } from "../../shared/search/submissionProfile";
import type { SearchProfileSelection } from "../../shared/search/SearchProfileContext";
import type { useReferenceGeneration } from "../../shared/search/useReferenceGeneration";
import { urlCriteria } from "./searchSubmission";

type PendingDefault = {
  criteria: string;
  profile: string | null;
  resetToken?: string;
};

export function usePendingSearchDefault({
  enabled,
  searchProfile,
  resolveWorkspaceDefault,
  adoptWorkspaceDefault,
  retrieval,
  requestGeneration,
}: Pick<SearchProfileSelection, "resolveWorkspaceDefault" | "adoptWorkspaceDefault"> & {
  enabled: boolean;
  searchProfile: string | null;
  retrieval: ReturnType<typeof useReferenceGeneration>;
  requestGeneration: string | null;
}) {
  const router = useAtlasRouter();
  const pending = useRef<PendingDefault | null>(null);
  const [waiting, setWaiting] = useState(false);
  function cancel() {
    pending.current = null;
    setWaiting(false);
  }

  // Back/Forward may restore the very same search and profile with a different reader.
  // An explicit choice also ends automatic resolution, even for the same profile ID.
  const followsDefault = Boolean(resolveWorkspaceDefault);
  useLayoutEffect(() => {
    if (!enabled || !followsDefault) return;
    const unsubscribe = router.history.subscribe(({ action }) => {
      if (pending.current && action.type !== "PUSH" && action.type !== "REPLACE")
        cancel();
    });
    return () => {
      unsubscribe();
      cancel();
    };
  }, [enabled, followsDefault, router, searchProfile]);

  function owns(request: PendingDefault) {
    const location = router.latestLocation;
    return (
      pending.current === request &&
      currentSearchLocation(router) !== null &&
      request.resetToken === location.state.atlasSearchReset &&
      request.criteria === urlCriteria(location.searchStr) &&
      request.profile === (location.search.search_profile ?? null) &&
      searchPage(location.search) === 1
    );
  }
  function reconcileLocation() {
    if (pending.current && !owns(pending.current)) cancel();
  }

  async function submit(
    query: string,
    urlProfile: string | null,
    commit: () => Promise<void>,
  ) {
    const request = {
      criteria: urlCriteria(query),
      profile: urlProfile,
      resetToken: router.latestLocation.state.atlasSearchReset,
    };
    pending.current = request;
    setWaiting(true);
    try {
      const result = await resolveSubmissionProfile(
        resolveWorkspaceDefault,
        retrieval,
        () => owns(request),
        commit,
      );
      if (result.kind !== "resolved") return;
      const { id, generation } = result.profile;
      await retrieval.applyGeneration(
        generation === requestGeneration ? undefined : generation,
        async () => {
          if (!owns(request)) return;
          const profile = id === searchProfile ? urlProfile : id;
          request.profile = profile;
          adoptWorkspaceDefault?.(id);
          if (profile !== (router.latestLocation.search.search_profile ?? null)) {
            await router.navigate({
              to: ".",
              search: (previous) => ({
                ...previous,
                search_profile: profile ?? undefined,
              }),
              hash: true,
              replace: true,
              resetScroll: false,
              state: true,
            });
          }
        },
      );
    } finally {
      if (pending.current === request) cancel();
    }
  }

  return { waiting, cancel, reconcileLocation, submit };
}
