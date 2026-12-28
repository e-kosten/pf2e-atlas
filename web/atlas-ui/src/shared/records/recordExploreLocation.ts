import {
  createContext,
  useCallback,
  useContext,
  useRef,
  type MouseEventHandler,
} from "react";
import { useRouter, useRouterState } from "@tanstack/react-router";
import { contextualGraphVisit } from "../../app/contextualBack";
import { atlasRouter, type AtlasRouter } from "../../app/router";
import { readingView, type RecordExploreTab } from "../../app/urlState";

export const OpenRecordProgression = createContext<
  MouseEventHandler<HTMLElement> | undefined
>(undefined);

type RecordExploreLocation = {
  mode: "read" | "explore";
  tab?: RecordExploreTab;
  progressionGraph?: true;
  setMode: (mode: "read" | "explore", tab?: RecordExploreTab) => void;
  setTab: (tab: string) => void;
  resetUnavailableVersions: () => void;
};

export const ContextualRecordExploreLocation = createContext<
  | (RecordExploreLocation & {
      contextual: {
        active: boolean;
        abilityKey?: string;
        visit?: string;
        owner?: string;
        inner?: boolean;
        bookmark?: import("./embeddedProgressionVisit").EmbeddedBookmark;
        registerNested: (
          owns: import("../../app/contextualBack").DraftTraversal,
        ) => () => void;
        push: (
          id: string,
          bookmark: import("./embeddedProgressionVisit").EmbeddedBookmark,
          replace?: boolean,
        ) => void;
      };
    })
  | undefined
>(undefined);

// During a lazy route change the next URL is published while the previous
// reader is still on screen. Its mode, tab and history visit must move together.
export function readerLocation({
  location,
  resolvedLocation,
  matches,
}: AtlasRouter["state"]) {
  return location.pathname === "/characters/progression" &&
    resolvedLocation &&
    !matches.some((match) => match.routeId === "/characters/progression")
    ? resolvedLocation
    : location;
}

/** The reader and Atlas browser history use the same short-lived visit identity. */
export function useRecordReadingVisit() {
  const router = useRouter({ warn: false }) ?? atlasRouter;
  return useRouterState({
    router,
    select: (state) => recordReadingVisit(router, readerLocation(state)),
  });
}

export function recordReadingVisit(
  router: AtlasRouter,
  location: AtlasRouter["state"]["location"],
) {
  return (
    contextualGraphVisit(router, location) ?? location.state.__TSR_key ?? location.href
  );
}

/** Reading mode and the active exploration task travel with this history entry. */
export function useContextualReader() {
  return useContext(ContextualRecordExploreLocation)?.contextual;
}

export function useRecordExploreLocation() {
  const contextual = useContext(ContextualRecordExploreLocation);
  const route = useRouteExploreLocation();
  return contextual ?? { ...route, contextual: undefined };
}

function useRouteExploreLocation(): RecordExploreLocation {
  const contextRouter = useRouter({ warn: false });
  const router = contextRouter ?? atlasRouter;
  const search = useRouterState({
    router,
    select: (state) => readerLocation(state).search,
  });
  const { view: mode = "read", tab, progressionGraph } = readingView(search);
  const resetPending = useRef(false);
  const update = useCallback(
    (mode: "read" | "explore", tab: RecordExploreTab | undefined, replace = false) => {
      const next = { ...router.latestLocation.search };
      if (mode === "explore") next.record_view = "explore";
      else delete next.record_view;
      if (mode !== "explore" || tab !== "progression")
        delete next.record_progression_view;
      if (tab) next.record_tab = tab;
      else delete next.record_tab;
      return router.navigate({
        to: ".",
        search: next,
        replace,
        hash: true,
        resetScroll: false,
        state: (state) => ({
          ...state,
          atlasEmbeddedRoot: replace
            ? (state.atlasEmbeddedRoot ?? state.__TSR_key)
            : undefined,
          atlasEmbeddedProgression: replace
            ? state.atlasEmbeddedProgression
            : undefined,
          atlasEmbeddedBookmark: replace ? state.atlasEmbeddedBookmark : undefined,
          atlasProgressionFollow: undefined,
        }),
      });
    },
    [router],
  );
  const resetUnavailableVersions = useCallback(() => {
    const view = readingView(router.latestLocation.search);
    if (view.view !== "explore" || view.tab !== "versions" || resetPending.current)
      return;
    resetPending.current = true;
    void update("read", undefined, true).finally(() => {
      resetPending.current = false;
    });
  }, [router, update]);
  return {
    mode,
    tab,
    progressionGraph,
    resetUnavailableVersions,
    setMode: (mode: "read" | "explore", targetTab?: RecordExploreTab) =>
      void update(mode, targetTab ?? readingView(router.latestLocation.search).tab),
    setTab: (tab: string) =>
      void update("explore", readingView({ record_tab: tab }).tab, true),
  };
}
