import { prepareSearchSubmission, urlCriteria } from "./searchSubmission";
import { usePendingSearchDefault } from "./usePendingSearchDefault";
import { useRouter } from "@tanstack/react-router";
import {
  userErrorMessage,
  isSharedFailure,
  lexicalInputExplanation,
} from "../../shared/feedback/errorMessages";
import {
  failedFilterTransport,
  searchPage as urlSearchPage,
} from "../../app/routeSearch";
import { totalPages } from "../../shared/search/pageMetrics";
import { searchDestination } from "../../app/destinations";
import {
  useEffect,
  useEffectEvent,
  useId,
  useLayoutEffect,
  useMemo,
  useReducer,
  useState,
  useRef,
} from "react";
import { hashKey, useQuery, useQueryClient } from "@tanstack/react-query";
import { searchExact, searchPage, searchRecovery } from "../../api/atlasApi";
import type { NameSuggestionContext } from "../../shared/search/useNameSuggestions";
import type { WorkspaceSearchDefault } from "../../shared/search/SearchProfileContext";
import { searchExecution } from "../../shared/search/searchExecution";
import {
  useReferenceGeneration,
  useReferenceGenerationAdoption,
} from "../../shared/search/useReferenceGeneration";
import { useReferenceQueryRetirement } from "../../shared/queries/useReferenceQueryRetirement";
import {
  assertKeywordSearch,
  assertSearchIdentity,
  assertSimilarityIdentity,
  assertSimilarityResultSource,
  matchesSimilaritySource,
  sameResultSort,
  sameSearchPageContext,
} from "../../shared/search/searchIdentity";
import {
  rememberRankedSimilaritySource,
  useSimilaritySource,
} from "../../shared/search/similarityQueries";
import { sameSimilaritySeed, searchSeed } from "../../shared/search/similaritySource";
import type {
  ExactSearchView,
  SearchRecoveryAction,
  FilterEditorView,
  SearchResultsPage,
  SearchResultsRequest,
  QueryPredicate,
} from "../../generated/atlas";
import {
  buildFilterDiscoveryContext,
  buildSearchRequest,
  effectiveResultSort,
  normalizeSortTransition,
  DEFAULT_SEARCH_STATE,
  encodeSearchState,
  hasExecutableSearch,
  searchStateQueryString,
  type SearchFormState,
} from "../../shared/filters/searchState";
import { useFilterDiscovery } from "../../shared/filters/useFilterDiscovery";
import {
  commonCondition,
  type FilterPanelState,
  type SearchSubmission,
  type SearchUpdateIntent,
} from "../../shared/filters/filterControls";
import {
  rootNavigation,
  useReferenceReading,
  type ReferenceReading,
  type ReadingRequest,
} from "../../shared/records/useReferenceReading";
import {
  useBrowsePositions,
  type BrowsePositions,
} from "../../shared/records/useBrowsePositions";
import {
  initialWorkspaceInteractionState,
  rememberKindPreference,
  workspaceInteractionReducer,
} from "./workspaceState";
import { useRouterState } from "@tanstack/react-router";
import { currentSearchLocation } from "../../app/searchLocation";
import {
  DEFAULT_SEARCH_PREFERENCES,
  effectiveMatchDisplay,
  type SearchPreferences,
} from "../../shared/search/searchPreferences";
import {
  isArtifactGenerationChanged,
  referenceQueryMeta,
} from "../../shared/queries/referenceQueries";
import { readingNavigationForUrl } from "../../shared/records/readingUrlNavigation";
import { recordNavigationIdentity } from "../../shared/records/recordNavigationIdentity";
import {
  journalPageResultKey,
  searchResultKey,
} from "../../shared/records/searchResultIdentity";
import {
  useSearchResultTable,
  type SearchResultTableState,
} from "./useSearchResultTable";
function readingRequestIdentity(request: ReadingRequest | null) {
  return JSON.stringify([
    recordNavigationIdentity(
      request?.navigation.record_key ?? null,
      request?.navigation,
    ),
    recordNavigationIdentity(request?.match?.record_key ?? null, request?.match),
    recordNavigationIdentity(request?.landing?.record_key ?? null, request?.landing),
  ]);
}

function urlReadingIdentity(route: ReturnType<typeof currentSearchLocation>) {
  return JSON.stringify([
    recordNavigationIdentity(route?.selectedRecordKey ?? null, route?.selection),
    recordNavigationIdentity(route?.landing?.record_key ?? null, route?.landing),
  ]);
}

function buildMainSearchRequest(
  ...args: Parameters<typeof buildSearchRequest>
): SearchResultsRequest {
  const request = buildSearchRequest(...args);
  return !request.spell_offer && request.criteria.kind === "text_search"
    ? { ...request, include_journal_pages: true }
    : request;
}

function searchExecutionKey(
  state: SearchFormState,
  profile: string | undefined,
  textMode: "hybrid" | "lexical",
) {
  return hashKey([
    hasExecutableSearch(state) && !(state.similarSeed && state.query.trim())
      ? buildMainSearchRequest(state, 1, null, profile, textMode)
      : null,
  ]);
}

const SEARCH_REQUEST_DEBOUNCE_MS = 300;
type ResultData = {
  page: SearchResultsPage;
  request: SearchResultsRequest;
  epoch: number;
};
type ResultsPending = "search" | "page" | "sort" | "page-size" | "refresh" | "evidence";

function matchesRankedContext(
  result: ResultData,
  requested: SearchResultsRequest,
  epoch: number,
) {
  return (
    result.epoch === epoch &&
    sameSearchPageContext(
      { ...result.request, result_detail: undefined },
      {
        ...requested,
        result_detail: undefined,
        expected_artifact_generation:
          requested.expected_artifact_generation ?? result.page.artifact_generation,
      },
    )
  );
}

export type SearchWorkspaceState = {
  search: SearchFormState;
  reading: ReferenceReading;
  positions: BrowsePositions;
  setSearch: FilterPanelState["setSearch"];
  acceptedSearchSubmission?: SearchSubmission;
  applySettings?: (next: SearchFormState, profile: string | null) => void;
  recoverFilterUrl: (restored: SearchFormState) => void;
  selectedRecordKey: string | null;
  selectedResultKey?: string | null;
  selectRecord: (
    recordKey: string | null,
    request?: ReadingRequest,
    generation?: string,
    resultKey?: string,
  ) => void;
  pageNumber: number;
  setPageNumber: (page: number) => void;
  resultPage: SearchResultsPage | undefined;
  resultTable?: SearchResultTableState;
  earlyExactMatches?: ExactSearchView;
  recoveryAction?: SearchRecoveryAction | null;
  dismissRecovery?: () => void;
  nameSuggestions?: NameSuggestionContext;
  resultFilter: QueryPredicate | null;
  filterEditor: FilterEditorView | undefined;
  refreshFilterInformation?: () => Promise<void>;
  filterApplicabilityCurrent: boolean;
  filterToolbarKindMatches?: boolean;
  filterCountsEnabled?: boolean;
  filterCountQueryKey?: readonly unknown[];
  evidencePending?: boolean;
  resultsPending?: ResultsPending;
  resultsPaused?: boolean;
  resultsRecovering?: boolean;
  refreshResults: () => Promise<void>;
  filterDiscoveryLoading: boolean;
  filterDiscoveryContext: import("../../generated/atlas").FilterDiscoveryContext;
  vocabularyScope: import("../../generated/atlas").FilterVocabularyScope;
  filterDiscoveryError: string | null;
  errorMessage: string | null;
  searchInputError?: string;
  resultsFailed?: boolean;
  resultsError?: unknown;
  referenceGeneration?: string | null;
  similaritySource?: ReturnType<typeof useSimilaritySource>;
  refresh: () => void;
  rerunSemantic?: () => void;
};
type UseAtlasWorkspaceOptions = {
  enabled?: boolean;
  tableEnabled?: boolean;
  referenceReady?: boolean;
  initialReferenceGeneration?: string;
  searchProfile: string | null;
  pendingUrlProfile?: string | null;
  searchProfileStored?: boolean;
  searchProfileUsable?: boolean;
  keywordSearch?: boolean;
  automaticKeyword?: boolean;
  semanticDefault?: string;
  promoteKeyword?: (id: string) => void;
  resolveWorkspaceDefault?: () => Promise<WorkspaceSearchDefault | undefined>;
  adoptWorkspaceDefault?: (id: string | null) => void;
  includeSearchProfileInUrl?: boolean;
  searchPreferences?: SearchPreferences;
};
export function useSearchWorkspace({
  enabled = true,
  tableEnabled = enabled,
  referenceReady = false,
  initialReferenceGeneration,
  searchProfile,
  pendingUrlProfile = null,
  searchProfileStored = true,
  searchProfileUsable = true,
  keywordSearch = false,
  automaticKeyword = false,
  semanticDefault,
  promoteKeyword,
  resolveWorkspaceDefault,
  adoptWorkspaceDefault,
  includeSearchProfileInUrl = true,
  searchPreferences = DEFAULT_SEARCH_PREFERENCES,
}: UseAtlasWorkspaceOptions): SearchWorkspaceState {
  const atlasRouter = useRouter();
  // Unresolved metadata is distinct from deliberate single-profile URL omission.
  // This literal comes from the existing selection owner and never enables reads.
  const urlProfile =
    searchProfile === null
      ? pendingUrlProfile
      : includeSearchProfileInUrl
        ? searchProfile
        : null;
  const [interaction, dispatch] = useReducer(
    workspaceInteractionReducer,
    searchPreferences,
    (preferences) => initialWorkspaceInteractionState(preferences, atlasRouter),
  );
  const { search, selectedRecordKey, activeSearch, resetToken } = interaction;
  const searchVersion = useRef(0);
  useEffect(
    () => () => {
      searchVersion.current += 1;
    },
    [enabled],
  );
  const location = useRouterState({ select: (state) => state.location });
  const urlPageNumber = urlSearchPage(atlasRouter.latestLocation.search);
  const [profilePaging, setProfilePaging] = useState({
    profile: searchProfile,
    resetPage: false,
  });
  const profileChanged = profilePaging.profile !== searchProfile;
  const resetProfilePage =
    enabled &&
    urlPageNumber !== 1 &&
    (profileChanged
      ? profilePaging.profile !== null &&
        atlasRouter.latestLocation.search.search_profile !== searchProfile
      : profilePaging.resetPage);
  if (profileChanged || profilePaging.resetPage !== resetProfilePage) {
    setProfilePaging({ profile: searchProfile, resetPage: resetProfilePage });
  }
  const pageNumber = resetProfilePage ? 1 : urlPageNumber;
  useLayoutEffect(() => {
    if (resetProfilePage && currentSearchLocation(atlasRouter))
      void atlasRouter.navigate({
        to: ".",
        hash: true,
        search: (search) => ({ ...search, page: undefined }),
        replace: true,
        resetScroll: false,
        state: true,
      });
  }, [atlasRouter, resetProfilePage]);
  const initialRoute = currentSearchLocation(atlasRouter);
  const failedTransport =
    initialRoute !== null &&
    failedFilterTransport("search", atlasRouter.latestLocation.search);
  const previousUrlCriteria = useRef(urlCriteria(atlasRouter.latestLocation.searchStr));
  const resetPending = resetToken !== atlasRouter.latestLocation.state.atlasSearchReset;
  const previousUrlReading = useRef(urlReadingIdentity(initialRoute));
  const pendingUrlReading = useRef<{ incoming: string; previous: string } | null>(null);
  const searchToken = useMemo(() => encodeSearchState(search), [search]);
  const availability = {
    id: searchProfile,
    storedVectors: searchProfileStored,
    usable: searchProfileUsable,
    keywordSearch,
  };
  const browseReady = searchExecution(availability, "list_records").ready;
  const similarReady = searchExecution(availability, "similar_records").ready;
  const {
    profile: requestProfile,
    mode: textMode,
    ready: textReady,
  } = searchExecution(availability, "text_search");
  const searchReady = search.similarSeed
    ? similarReady
    : search.query.trim()
      ? textReady
      : browseReady;
  const activeSearchReady = activeSearch.similarSeed
    ? similarReady
    : activeSearch.query.trim()
      ? textReady
      : browseReady;
  const searchExecutionToken = searchExecutionKey(search, requestProfile, textMode);
  const activeSearchExecutionToken = searchExecutionKey(
    activeSearch,
    requestProfile,
    textMode,
  );
  const searchDebouncing = activeSearchExecutionToken !== searchExecutionToken;
  const retrieval = useReferenceGeneration(
    activeSearchExecutionToken,
    enabled && initialRoute !== null && !failedTransport && !resetPending,
  );
  // Both initial requests can use the same verified snapshot before either returns.
  const requestGeneration =
    retrieval.generation ??
    (retrieval.epoch === 0 ? (initialReferenceGeneration ?? null) : null);
  const pendingDefault = usePendingSearchDefault({
    enabled,
    searchProfile,
    resolveWorkspaceDefault,
    adoptWorkspaceDefault,
    retrieval,
    requestGeneration,
  });
  const visibleSource = searchSeed(search);
  const activeSource = searchSeed(activeSearch);
  const sameSource = sameSimilaritySeed(visibleSource, activeSource);
  const similaritySource = useSimilaritySource(
    retrieval.active && !retrieval.recovering && !search.filterError
      ? visibleSource
      : null,
    retrieval.generation,
  );
  // A cold tab resolves its title before admitting its own expensive ranking job.
  // A transient title failure still permits ranking to supply a verified descriptor.
  const awaitingSource =
    activeSource !== null && (!sameSource || similaritySource.isPending);
  const canUseSearch =
    enabled && initialRoute !== null && !failedTransport && !resetPending;
  const canUseResults = canUseSearch && hasExecutableSearch(activeSearch);
  const canRunResultSearch =
    canUseResults &&
    !pendingDefault.waiting &&
    !searchDebouncing &&
    activeSearchReady &&
    sameSource &&
    !awaitingSource;
  const activeRequest = hasExecutableSearch(activeSearch)
    ? buildMainSearchRequest(
        activeSearch,
        pageNumber,
        requestGeneration,
        requestProfile,
        textMode,
      )
    : null;
  const requested =
    canUseSearch && hasExecutableSearch(search)
      ? searchDebouncing
        ? buildMainSearchRequest(
            search,
            pageNumber,
            requestGeneration,
            requestProfile,
            textMode,
          )
        : activeRequest
      : null;
  const reading = useReferenceReading(
    initialRoute?.selectedRecordKey
      ? {
          navigation:
            initialRoute.selection ?? rootNavigation(initialRoute.selectedRecordKey),
          landing: initialRoute.landing,
        }
      : null,
    enabled &&
      initialRoute !== null &&
      !failedTransport &&
      !resetPending &&
      !search.filterWasReset &&
      !retrieval.recovering,
    retrieval.epoch,
    undefined,
    undefined,
    {
      includeCharacterSheet: true,
      relatedProfile: {
        id: searchProfile,
        storedVectors: searchProfileStored,
        preferences: searchPreferences,
      },
    },
  );
  const inspectReading = reading.select;
  const positions = useBrowsePositions();
  const restoreLocation = useEffectEvent(() => {
    if (!enabled) return;
    const route = currentSearchLocation(atlasRouter);
    if (!route) return;
    const restored = initialWorkspaceInteractionState(searchPreferences, atlasRouter);
    const incomingCriteria = urlCriteria(atlasRouter.latestLocation.searchStr);
    const resetChanged =
      resetToken !== atlasRouter.latestLocation.state.atlasSearchReset;
    const criteriaChanged =
      previousUrlCriteria.current !== incomingCriteria || resetChanged;
    pendingDefault.reconcileLocation();
    if (criteriaChanged) {
      searchVersion.current += 1;
    }
    previousUrlCriteria.current = incomingCriteria;
    // Decoding fills an omitted ranking; that alone must not commit a local edit.
    if (
      criteriaChanged &&
      (resetChanged ||
        searchStateQueryString(restored.search) !==
          searchStateQueryString({
            ...search,
            ranking: search.ranking ?? searchPreferences.ranking,
          }) ||
        restored.search.filterError !== search.filterError ||
        restored.search.filterWasReset !== search.filterWasReset)
    ) {
      dispatch({
        type: "url.restored",
        resetToken: restored.resetToken,
        search: restored.search,
        selectedRecordKey: route.selectedRecordKey ?? null,
      });
    } else {
      if (selectedRecordKey !== route.selectedRecordKey)
        dispatch({
          type: "record.selected",
          recordKey: route.selectedRecordKey ?? null,
        });
    }
    const request = route.selectedRecordKey
      ? {
          navigation: route.selection ?? rootNavigation(route.selectedRecordKey),
          landing: route.landing,
        }
      : null;
    const incomingReading = urlReadingIdentity(route);
    const readingChanged = previousUrlReading.current !== incomingReading;
    previousUrlReading.current = incomingReading;
    const currentSelection = reading.detail
      ? readingNavigationForUrl(reading.detail.selected, reading.request)
      : (reading.request?.match ?? reading.request?.navigation);
    const currentLanding = reading.landing ?? reading.request?.landing;
    if (
      readingChanged &&
      (recordNavigationIdentity(
        currentSelection?.record_key ?? null,
        currentSelection,
      ) !==
        recordNavigationIdentity(
          request?.navigation.record_key ?? null,
          request?.navigation,
        ) ||
        recordNavigationIdentity(currentLanding?.record_key ?? null, currentLanding) !==
          recordNavigationIdentity(
            request?.landing?.record_key ?? null,
            request?.landing,
          ))
    ) {
      pendingUrlReading.current = {
        incoming: readingRequestIdentity(request),
        previous: readingRequestIdentity(reading.request),
      };
      inspectReading(request, retrieval.generation);
    } else if (readingChanged) {
      pendingUrlReading.current = null;
    }
  });
  useLayoutEffect(() => {
    restoreLocation();
  }, [enabled, location]);

  useEffect(() => {
    if (search === activeSearch) return;
    const timeout = window.setTimeout(() => {
      dispatch({ type: "search.executionCommitted", search });
    }, SEARCH_REQUEST_DEBOUNCE_MS);
    return () => window.clearTimeout(timeout);
  }, [search, searchToken, activeSearch]);
  const client = useQueryClient();
  const workspaceId = useId();
  const visible =
    effectiveMatchDisplay(
      searchPreferences.matchDisplay,
      Boolean(activeSearch.similarSeed),
    ) !== "hidden";
  const context = hashKey([activeSearchExecutionToken, retrieval.epoch, pageNumber]);
  const [projection, setProjection] = useState({
    context,
    visible,
    detail: visible ? ("evidence" as const) : ("records" as const),
    revision: 0,
    retained: undefined as ResultData | undefined,
  });
  const resultRequest = activeRequest && {
    ...activeRequest,
    ...(projection.detail === "evidence" && { result_detail: "evidence" as const }),
  };
  const resultsKeyFor = (
    request: SearchResultsRequest | null,
    generation: string | null,
  ) => [
    "results",
    request,
    retrieval.epoch,
    generation,
    request?.result_detail === "evidence" && projection.revision
      ? [workspaceId, projection.revision]
      : null,
  ];
  const resultsKey = resultsKeyFor(resultRequest, requestGeneration);
  if (projection.context !== context || projection.visible !== visible) {
    const retained =
      projection.context === context
        ? (client.getQueryData<ResultData>(resultsKey) ?? projection.retained)
        : undefined;
    setProjection({
      context,
      visible,
      // Hiding during the first fetch lets that request supply the page.
      detail:
        visible || (!retained && projection.context === context)
          ? "evidence"
          : "records",
      revision: projection.revision + Number(visible && !projection.visible),
      retained,
    });
  }
  const heldPage =
    projection.context === context &&
    projection.retained?.page.artifact_generation === retrieval.generation &&
    !retrieval.recovering
      ? projection.retained
      : undefined;
  const [generationFailure, setGenerationFailure] = useState<{
    epoch: number;
    error: Error;
  } | null>(null);
  const pausedError =
    generationFailure?.epoch === retrieval.epoch ? generationFailure.error : null;
  const allowNameLookup =
    referenceReady &&
    retrieval.active &&
    !retrieval.recovering &&
    !pausedError &&
    !search.filterError &&
    !search.filterWasReset &&
    !visibleSource;
  const exactText = search.query.trim();
  const exactEnabled = allowNameLookup && pageNumber === 1 && exactText.length > 0;
  const exactKey = (generation: string | null) => [
    "search-exact",
    exactText,
    search.spellOffer,
    search.filter,
    retrieval.epoch,
    generation,
  ];
  const exactQuery = useQuery({
    queryKey: exactKey(requestGeneration),
    meta: referenceQueryMeta,
    enabled: exactEnabled,
    retry: false,
    queryFn: ({ signal }) =>
      searchExact(
        {
          spell_offer: search.spellOffer,
          query: exactText,
          filter: search.filter,
          expected_artifact_generation: requestGeneration,
        },
        signal,
      ),
  });
  useReferenceQueryRetirement(exactKey(requestGeneration));
  useReferenceGenerationAdoption(
    retrieval,
    exactQuery,
    exactEnabled ? exactQuery.data?.artifact_generation : undefined,
    exactKey(exactQuery.data?.artifact_generation ?? null),
  );
  const exactMatches =
    exactEnabled && exactQuery.data?.artifact_generation === requestGeneration
      ? exactQuery.data
      : undefined;
  const recoveryRequest =
    !search.spellOffer && requestGeneration
      ? {
          query: exactText,
          filter: search.filter,
          mode: textMode,
          search_content: search.searchContent ?? ("all" as const),
          include_journal_pages: true,
          expected_artifact_generation: requestGeneration,
        }
      : null;
  const recoveryKey = ["search-recovery", recoveryRequest, retrieval.epoch];
  const recoveryIdentity = hashKey(recoveryKey);
  const [dismissedRecovery, setDismissedRecovery] = useState<string>();
  const recoveryDismissed = dismissedRecovery === recoveryIdentity;
  if (dismissedRecovery && !recoveryDismissed) setDismissedRecovery(undefined);
  const recoveryQuery = useQuery({
    queryKey: recoveryKey,
    meta: referenceQueryMeta,
    enabled:
      exactEnabled &&
      !searchDebouncing &&
      !!recoveryRequest &&
      !recoveryDismissed &&
      (exactMatches?.total === 0 || exactQuery.isError),
    retry: false,
    queryFn: ({ signal }) => {
      if (!recoveryRequest)
        throw new Error("Search recovery requires a reference generation");
      return searchRecovery(recoveryRequest, signal);
    },
  });
  useReferenceQueryRetirement(recoveryKey);
  const [lastDisplayedPage, setLastDisplayedPage] = useState<ResultData>();
  const resultsQuery = useQuery<ResultData>({
    queryKey: resultsKey,
    meta: referenceQueryMeta,
    enabled:
      canRunResultSearch &&
      !retrieval.recovering &&
      !pausedError &&
      (visible || !heldPage),
    staleTime: 20000,
    queryFn: async ({ signal }) => {
      if (!resultRequest) throw new Error("Search criteria are unavailable.");
      const ticket = retrieval.capture(signal);
      const version = searchVersion.current;
      const page = await searchPage(resultRequest, signal);
      assertSearchIdentity(
        page,
        requestProfile,
        activeSearch.similarityGeneration ?? requestGeneration,
        effectiveResultSort(activeSearch),
        activeSearch.similarSeed || activeSearch.query.trim()
          ? (activeSearch.searchContent ?? "all")
          : undefined,
      );
      if (
        activeSearch.spellOffer &&
        (!page.spell_offer ||
          page.spell_offer.source.choice.visit_scope !==
            activeSearch.spellOffer.visit_scope ||
          page.spell_offer.members.length !== page.rows.length ||
          page.rows.some(
            (row, i) =>
              page.spell_offer?.members[i]?.record_key !== row.record.record_key,
          ))
      ) {
        throw new Error("Search results do not match this spell choice.");
      }
      const source = searchSeed(activeSearch);
      if (source) {
        assertSimilarityResultSource(page, source);
        assertSimilarityIdentity(
          page,
          activeSearch.similarity,
          activeSearch.sourceSections,
          activeSearch.searchContent ?? "all",
        );
      }
      if (textMode === "lexical" && activeSearch.query.trim())
        assertKeywordSearch(page);
      if (
        activeSearch.query.trim() &&
        page.ranking !== (activeSearch.ranking ?? "score")
      )
        throw new Error("Search response used a different ranking");
      const owner = retrieval.current(ticket);
      if (
        source &&
        page.mode.kind === "similar_records" &&
        owner &&
        (!owner.generation || owner.generation === page.artifact_generation) &&
        version === searchVersion.current
      ) {
        rememberRankedSimilaritySource(
          client,
          {
            artifact_generation: page.artifact_generation,
            source: page.mode.source ?? { seed: source, title: page.mode.seed.title },
          },
          retrieval.generation,
        );
      }
      const result = {
        page,
        request: {
          ...resultRequest,
          expected_artifact_generation:
            activeSearch.similarityGeneration ?? page.artifact_generation,
        },
        epoch: retrieval.epoch,
      };
      retrieval.adopt(ticket, page.artifact_generation, {
        queryKey: resultsKeyFor(result.request, page.artifact_generation),
        data: result,
      });
      return result;
    },
  });
  useReferenceQueryRetirement(resultsKey);
  useReferenceGenerationAdoption(
    retrieval,
    resultsQuery,
    resultsQuery.data?.page.artifact_generation,
    resultsKeyFor(
      resultsQuery.data?.request ?? null,
      resultsQuery.data?.page.artifact_generation ?? null,
    ),
  );
  useEffect(() => {
    const response = resultsQuery.data?.page;
    const route = currentSearchLocation(atlasRouter);

    if (
      !canRunResultSearch ||
      retrieval.recovering ||
      !route ||
      !response ||
      !resultsQuery.isSuccess ||
      resultsQuery.isFetching ||
      activeSearchExecutionToken !== searchExecutionToken ||
      urlSearchPage(atlasRouter.latestLocation.search) !== pageNumber ||
      response.page.number !== pageNumber ||
      response.page.size !== activeSearch.pageSize ||
      response.artifact_generation !== retrieval.generation ||
      (requestProfile !== undefined && response.search_profile !== requestProfile) ||
      urlCriteria(route.query ?? "") !==
        urlCriteria(searchStateQueryString(activeSearch, urlProfile)) ||
      (atlasRouter.latestLocation.search.search_profile ?? null) !== urlProfile
    )
      return;
    const lastPage = response.page.total === 0 ? 1 : totalPages(response.page);
    if (lastPage < 1n || BigInt(pageNumber) <= lastPage) return;
    // Only the settled response for this exact request may reduce the URL page.
    void atlasRouter.navigate({
      ...searchDestination({ ...route, page: Number(lastPage) }),
      hash: true,
      replace: true,
      resetScroll: false,
      state: true,
    });
  }, [
    canRunResultSearch,
    retrieval.recovering,
    retrieval.generation,
    resultsQuery.data,
    resultsQuery.isSuccess,
    resultsQuery.isFetching,
    activeSearchExecutionToken,
    searchExecutionToken,
    activeSearch,
    pageNumber,
    requestProfile,
    urlProfile,
    atlasRouter,
  ]);
  // A copied Custom search can pin an old inventory even in a current workspace.
  // Keep that failure with the URL so it cannot pause an unrelated next search.
  const changed = [
    activeSearch.similarityGeneration ? null : resultsQuery.error,
    exactEnabled ? exactQuery.error : null,
    reading.error,
  ].find(isArtifactGenerationChanged);
  if (!pausedError && changed)
    setGenerationFailure({ epoch: retrieval.epoch, error: changed });
  const resultsError =
    pausedError ??
    (requested &&
    sameSource &&
    !pendingDefault.waiting &&
    !searchDebouncing &&
    !resultsQuery.isFetching
      ? resultsQuery.error
      : null);
  const resultsPaused = isArtifactGenerationChanged(resultsError);
  function refreshResults() {
    pendingDefault.cancel();
    return retrieval.refresh(async () => {
      await atlasRouter.navigate({
        to: ".",
        hash: true,
        search: (search) => ({ ...search, page: undefined }),
        replace: true,
        resetScroll: false,
        state: true,
      });
    });
  }
  useEffect(() => {
    const pending = pendingUrlReading.current;
    if (pending) {
      const current = readingRequestIdentity(reading.request);
      if (current !== pending.incoming && current === pending.previous) return;
      pendingUrlReading.current = null;
    }
    const view = currentSearchLocation(atlasRouter);
    if (
      !enabled ||
      !reading.detail ||
      search.filterWasReset ||
      !view ||
      view.selectedRecordKey !== reading.detail.record.record_key
    )
      return;
    const selected = readingNavigationForUrl(reading.detail.selected, reading.request);
    const selection =
      selected.spell_rank !== undefined ||
      selected.embedded_path.length ||
      selected.field ||
      selected.passage ||
      selected.source_fingerprint
        ? selected
        : undefined;
    const destination = searchDestination({
      selectedRecordKey: reading.detail.record.record_key,
      query: view.query,
      selection,
      landing: reading.landing ?? reading.request?.landing,
      view: view.view,
      tab: view.tab,
      progressionGraph: view.progressionGraph,
      page: urlSearchPage(atlasRouter.latestLocation.search),
    });
    if (atlasRouter.buildLocation(destination).href !== atlasRouter.latestLocation.href)
      void atlasRouter.navigate({
        ...destination,
        hash: true,
        replace: true,
        resetScroll: false,
        state: true,
      });
  }, [
    enabled,
    reading.detail,
    reading.request,
    reading.landing,
    search,
    urlProfile,
    pageNumber,
    atlasRouter,
  ]);

  useEffect(() => {
    if (
      !enabled ||
      search.filterWasReset ||
      failedTransport ||
      resetPending ||
      (urlProfile === null && !keywordSearch) ||
      !currentSearchLocation(atlasRouter)
    )
      return;
    if ((atlasRouter.latestLocation.search.search_profile ?? null) === urlProfile)
      return;
    void atlasRouter.navigate({
      to: ".",
      hash: true,
      search: (search) => ({ ...search, search_profile: urlProfile ?? undefined }),
      replace: true,
      resetScroll: false,
      state: true,
    });
  }, [
    enabled,
    urlProfile,
    keywordSearch,
    search.filterWasReset,
    failedTransport,
    resetPending,
    atlasRouter,
  ]);

  const filterDiscoveryContext = buildFilterDiscoveryContext(
    search,
    requestProfile,
    retrieval.generation ?? undefined,
  );
  const filterDiscovery = useFilterDiscovery({
    context: filterDiscoveryContext,
    includeSearchToolbar: true,
    enabled:
      enabled &&
      initialRoute !== null &&
      !failedTransport &&
      !resetPending &&
      !search.filterWasReset &&
      !retrieval.recovering,
    queryKeyPrefix: ["filter-discovery", retrieval.epoch],
    catalogIdentity: [retrieval.epoch],
  });
  function setSearch(
    input: SearchFormState,
    intent: SearchUpdateIntent = "edit",
    submission?: SearchSubmission,
    rerunSemantic = false,
  ) {
    searchVersion.current += 1;
    pendingDefault.cancel();
    const transition = prepareSearchSubmission(
      search,
      input,
      intent,
      atlasRouter.latestLocation.state.atlasSearchBrowseSort,
    );
    if (transition.kind === "record") {
      selectRecord(transition.recordKey, undefined, submission);
      return;
    }
    const next = transition.search;
    const kind = filterDiscovery.filterEditor?.groups
      .flatMap((group) => group.fields)
      .find((field) => field.definition.path === "kind");
    if (
      kind &&
      JSON.stringify(commonCondition(search.filter, kind.definition)) !==
        JSON.stringify(commonCondition(next.filter, kind.definition))
    )
      rememberKindPreference(next.filter, kind.definition);
    const model =
      keywordSearch &&
      next.query &&
      !next.filterError &&
      (rerunSemantic || (intent === "submit" && automaticKeyword))
        ? semanticDefault
        : undefined;
    const commit = async (selected: string | null) => {
      if (model && !resolveWorkspaceDefault) promoteKeyword?.(model);
      if (intent === "submit") {
        setDismissedRecovery(undefined);
        dispatch({ type: "search.submitted", search: next, submission });
      } else dispatch({ type: "search.changed", search: next });
      await atlasRouter.navigate({
        ...searchDestination({
          ...currentSearchLocation(atlasRouter),
          selectedRecordKey,
          query: searchStateQueryString(next, selected),
          page: 1,
        }),
        replace: transition.replace,
        state: transition.state,
        resetScroll: false,
      });
    };
    if (
      intent === "submit" &&
      next.query &&
      !next.filterError &&
      resolveWorkspaceDefault
    ) {
      void pendingDefault.submit(
        searchStateQueryString(next, urlProfile),
        urlProfile,
        () => commit(urlProfile),
      );
    } else if (model && promoteKeyword) {
      void retrieval.refresh(() => commit(model));
    } else {
      void commit(urlProfile);
    }
  }
  function selectRecord(
    recordKey: string | null,
    request?: ReadingRequest,
    submission?: SearchSubmission,
    generation?: string,
    resultKey?: string,
  ) {
    dispatch({ type: "record.selected", recordKey, submission });
    const searchQuery = searchStateQueryString(search, urlProfile);
    const selectedPart = request?.navigation.embedded_path.length
      ? request.navigation
      : undefined;
    const expectedGeneration =
      generation ?? result?.page.artifact_generation ?? retrieval.generation;
    const origin =
      recordKey && resultKey && expectedGeneration
        ? { key: resultKey, recordKey, generation: expectedGeneration }
        : undefined;
    void atlasRouter.navigate({
      ...searchDestination({
        selectedRecordKey: recordKey,
        selection: selectedPart,
        query: searchQuery,
        page: pageNumber,
      }),
      replace: !selectedPart,
      resetScroll: false,
      state: (previous) => ({ ...previous, atlasSearchResultOrigin: origin }),
    });
    reading.select(
      recordKey ? (request ?? { navigation: rootNavigation(recordKey) }) : null,
      expectedGeneration,
    );
  }
  const candidate = resultsQuery.data ?? heldPage;
  const currentPage =
    requested &&
    candidate &&
    !retrieval.recovering &&
    (canRunResultSearch ||
      (canUseResults && (!activeSearchReady || pendingDefault.waiting))) &&
    matchesRankedContext(candidate, requested, retrieval.epoch) &&
    matchesSimilaritySource(candidate.page, visibleSource) &&
    candidate.page.page.number === pageNumber &&
    candidate.page.page.size === search.pageSize &&
    sameResultSort(candidate.page.sort, effectiveResultSort(search))
      ? candidate
      : undefined;
  const correctingPage = Boolean(
    currentPage &&
    !resultsError &&
    currentPage.page.page.total > 0 &&
    BigInt(pageNumber) > totalPages(currentPage.page.page),
  );
  const pendingReplacement = Boolean(
    requested &&
    !resultsError &&
    !retrieval.recovering &&
    (searchDebouncing ||
      awaitingSource ||
      pendingDefault.waiting ||
      resultsQuery.isFetching ||
      correctingPage),
  );
  const retainedPage =
    !currentPage &&
    pendingReplacement &&
    requested &&
    lastDisplayedPage &&
    matchesRankedContext(lastDisplayedPage, requested, retrieval.epoch) &&
    matchesSimilaritySource(lastDisplayedPage.page, visibleSource)
      ? lastDisplayedPage
      : undefined;
  const result = correctingPage ? undefined : (currentPage ?? retainedPage);
  // Record the page accepted for this render, including when clearing an incompatible page.
  if (lastDisplayedPage !== result) setLastDisplayedPage(result);
  const earlyExactMatches =
    !search.spellOffer && !result && exactMatches?.matches.length
      ? exactMatches
      : undefined;
  // The URL tracks the page currently being read. A Search history entry
  // separately remembers the result that opened that reader.
  const origin = location.state.atlasSearchResultOrigin;
  const visibleOrigin =
    origin?.recordKey === selectedRecordKey &&
    origin.generation ===
      (result?.page.artifact_generation ?? earlyExactMatches?.artifact_generation);
  const currentPageAddress = initialRoute?.selection;
  const fallbackPageKey =
    currentPageAddress?.embedded_path.length === 1 &&
    currentPageAddress.embedded_path[0].collection === "/pages"
      ? journalPageResultKey(currentPageAddress)
      : undefined;
  const restoredOrigin =
    visibleOrigin &&
    origin &&
    result?.page.rows.some((row) => searchResultKey(row) === origin.key)
      ? origin.key
      : undefined;
  const directResult = fallbackPageKey
    ? result?.page.rows.some((row) => searchResultKey(row) === fallbackPageKey)
      ? fallbackPageKey
      : null
    : selectedRecordKey;
  const selectedResultKey = restoredOrigin ?? directResult;
  const evidencePending = visible && result?.page.result_detail !== "evidence";
  let resultsPending: ResultsPending | undefined;
  if (retainedPage) {
    if (retainedPage.page.page.size !== search.pageSize) resultsPending = "page-size";
    else if (!sameResultSort(retainedPage.page.sort, effectiveResultSort(search)))
      resultsPending = "sort";
    else resultsPending = "page";
  } else if (!result && pendingReplacement && (searchReady || earlyExactMatches)) {
    resultsPending = "search";
  } else if (currentPage && resultsQuery.isFetching && !resultsError) {
    resultsPending = evidencePending ? "evidence" : "refresh";
  }
  const editor = filterDiscovery.filterEditor;
  const currentEditor = Boolean(
    editor &&
    editor.artifact_generation === retrieval.generation &&
    filterDiscovery.filterApplicabilityCurrent,
  );
  const matchingPage =
    result?.page.artifact_generation === retrieval.generation &&
    JSON.stringify(result?.request.criteria.filter ?? null) ===
      JSON.stringify(filterDiscoveryContext.filter ?? null);
  const tableKind =
    editor?.artifact_generation === retrieval.generation
      ? (editor?.search_toolbar?.table_kind ?? null)
      : null;
  const tableActive =
    tableEnabled &&
    canUseSearch &&
    !retrieval.recovering &&
    !resultsError &&
    !search.filterError;
  const resultTable = useSearchResultTable({
    spellOffer: search.spellOffer,
    active: tableEnabled && canUseSearch,
    offeredKind:
      tableActive && filterDiscovery.filterToolbarKindMatches ? tableKind : null,
    confirmedKind:
      tableEnabled &&
      canUseSearch &&
      !retrieval.recovering &&
      !search.filterError &&
      !search.filterWasReset
        ? !hasExecutableSearch(search)
          ? null
          : tableActive && currentEditor && (tableKind === null || matchingPage)
            ? tableKind
            : undefined
        : undefined,
    page: result?.page,
    epoch: retrieval.epoch,
  });
  const tableError = resultTable?.error;
  if (
    !pausedError &&
    tableError instanceof Error &&
    isArtifactGenerationChanged(tableError)
  )
    setGenerationFailure({ epoch: retrieval.epoch, error: tableError });
  const searchInputError = lexicalInputExplanation(resultsError);
  const errorMessage = searchInputError ? null : messageFromError(resultsError);
  return {
    search,
    setSearch,
    acceptedSearchSubmission: interaction.acceptedSearchSubmission,
    rerunSemantic:
      keywordSearch &&
      semanticDefault &&
      promoteKeyword &&
      search.query.trim() &&
      !search.filterError &&
      !retrieval.recovering &&
      result?.page.mode.kind === "text_search" &&
      result.page.mode.mode === "lexical"
        ? () => setSearch(search, "submit", undefined, true)
        : undefined,
    applySettings: async (next, profile) => {
      searchVersion.current += 1;
      pendingDefault.cancel();
      const committed = normalizeSortTransition(search, next);
      const nextGeneration = committed.similarityGeneration;
      const recoveringCustom = resultsPaused && Boolean(search.similarityGeneration);
      await retrieval.applyGeneration(
        nextGeneration,
        () => {
          dispatch({ type: "search.settingsApplied", search: committed });
          void atlasRouter.navigate({
            ...searchDestination({
              ...currentSearchLocation(atlasRouter),
              selectedRecordKey,
              query: searchStateQueryString(committed, profile),
              selection: reading.detail
                ? readingNavigationForUrl(reading.detail.selected, reading.request)
                : (reading.request?.match ?? reading.request?.navigation),
              landing: reading.landing ?? reading.request?.landing,
              page: 1,
            }),
            replace: true,
            resetScroll: false,
            state: true,
          });
        },
        recoveringCustom ? "recovery" : "settings",
      );
    },
    recoverFilterUrl: (restored) => {
      pendingDefault.cancel();
      dispatch({
        type: "url.restored",
        resetToken: atlasRouter.latestLocation.state.atlasSearchReset,
        search: restored,
        selectedRecordKey: null,
      });
      reading.select(null);
    },

    reading: isArtifactGenerationChanged(reading.error)
      ? { ...reading, retry: () => void refreshResults() }
      : reading,
    positions,
    selectedRecordKey,
    selectedResultKey,
    selectRecord: (key, request, generation, resultKey) =>
      selectRecord(key, request, undefined, generation, resultKey),
    pageNumber,
    setPageNumber: (nextPage) => {
      if (!resultsPaused && !retrieval.recovering && nextPage !== pageNumber) {
        void atlasRouter.navigate({
          ...searchDestination({
            ...currentSearchLocation(atlasRouter),
            page: nextPage,
          }),
          replace: false,
          resetScroll: false,
          state: true,
        });
      }
    },
    resultPage: result?.page,
    resultTable,
    earlyExactMatches,
    dismissRecovery: () => setDismissedRecovery(recoveryIdentity),
    recoveryAction:
      !recoveryDismissed &&
      exactEnabled &&
      !exactMatches?.total &&
      !pendingReplacement &&
      !resultsError &&
      currentPage &&
      currentPage.page.artifact_generation ===
        recoveryQuery.data?.artifact_generation &&
      !currentPage.page.rows.some(
        (row) => row.journal_page || row.exact_journal_pages?.pages.length,
      )
        ? recoveryQuery.data.action
        : undefined,
    nameSuggestions: {
      spellOffer: search.spellOffer,
      enabled: allowNameLookup,
      filter: search.filter,
      generation: requestGeneration,
      epoch: retrieval.epoch,
      onSelect: (key, generation) =>
        selectRecord(key, undefined, undefined, generation),
    },
    resultFilter: result?.request.criteria.filter ?? null,
    filterEditor: filterDiscovery.filterEditor,
    refreshFilterInformation: refreshResults,
    filterApplicabilityCurrent: filterDiscovery.filterApplicabilityCurrent,
    filterToolbarKindMatches: filterDiscovery.filterToolbarKindMatches,
    filterCountsEnabled: filterDiscovery.filterCountsEnabled && browseReady,
    filterCountQueryKey: filterDiscovery.filterCountQueryKey,
    filterDiscoveryContext: filterDiscovery.filterDiscoveryContext,
    vocabularyScope: filterDiscovery.vocabularyScope,
    filterDiscoveryError: filterDiscovery.errorMessage,
    evidencePending,
    resultsPending,
    resultsPaused,
    resultsRecovering: retrieval.recovering,
    refreshResults,
    filterDiscoveryLoading: filterDiscovery.loading,
    errorMessage,
    searchInputError,
    similaritySource,
    resultsFailed: !!resultsError,
    resultsError,
    referenceGeneration: retrieval.generation,
    refresh: () => {
      if (!enabled) {
        return;
      }
      if (resultsPaused) {
        void refreshResults();
        return;
      }
      if (canRunResultSearch) {
        void resultsQuery.refetch();
      }
      if (!(visible && heldPage && resultsQuery.error)) reading.retry();
    },
  };
}
function messageFromError(error: unknown): string | null {
  if (!error) {
    return null;
  }
  if (isSharedFailure(error)) return null;
  return userErrorMessage(error, "Try searching again.");
}
export function resetSearchState(): SearchFormState {
  return DEFAULT_SEARCH_STATE;
}
