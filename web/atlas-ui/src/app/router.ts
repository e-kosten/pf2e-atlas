import { useRouter } from "@tanstack/react-router";
import { createRouter, type RouterHistory } from "@tanstack/react-router";
import { routeTree } from "../routeTree.gen";
import { macHistoryEnabled } from "./desktopBridge";
import { createMacBrowserHistory } from "./desktopMacHistory";
import { parseSearchParams, stringifySearchParams } from "./urlState";

export function createAtlasRouter(
  history?: RouterHistory,
  scrollRestoration: boolean | (() => boolean) = true,
) {
  const router = createRouter({
    history,
    routeTree,
    parseSearch: parseSearchParams,
    stringifySearch: stringifySearchParams,
    pathParamsAllowedCharacters: [":"],
    defaultPreload: false,
    defaultPendingMs: 500,
    scrollRestoration: scrollRestoration === true,
  });
  if (typeof scrollRestoration === "function") {
    // The per-tab predicate gates render-time scrolling. Initializing with it
    // would also register document listeners that keep closed routers alive.
    router.update({ ...router.options, scrollRestoration });
  }
  return router;
}

export const atlasRouter = createAtlasRouter(
  macHistoryEnabled() ? createMacBrowserHistory() : undefined,
);
export function useAtlasRouter() {
  return useRouter({ warn: false }) ?? atlasRouter;
}

export type AtlasSection =
  "search" | "lists" | "encounters" | "characters" | "reference";
export type AtlasRouter = ReturnType<typeof createAtlasRouter>;

declare module "@tanstack/react-router" {
  interface StaticDataRouteOption {
    section?: AtlasSection;
  }
  interface Register {
    router: AtlasRouter;
  }
  interface HistoryState {
    atlasSearchReset?: string;
    atlasSearchResultOrigin?: {
      key: string;
      recordKey: string;
      generation: string;
    };
    atlasSearchBrowseSort?: import("../shared/filters/searchState").BrowseResultSort;
    atlasComparisonControl?: {
      seed: import("../generated/atlas").SimilaritySeed;
      open: import("../shared/search/SimilarityFailure").ComparisonControl;
    };
    atlasReadingDismissal?: string;
    atlasProgressionFollow?: string;
    atlasProgressionBookmark?: import("../shared/records/progressionVisit").ProgressionInspectionBookmark;
    atlasEmbeddedProgression?: string;
    atlasEmbeddedRoot?: string;
    atlasEmbeddedBookmark?: import("../shared/records/embeddedProgressionVisit").EmbeddedBookmark;
    atlasProgressionVisit?: string;
    atlasProgressionResultsVisit?: string;
    atlasProgressionResultsOrigin?: import("./progressionLocation").ProgressionResultsOrigin;
    atlasCharacterLinks?: {
      session: string;
      origin: { href: string; index: number; key?: string };
      frames: string[];
    };
    atlasFilterResetNotice?: boolean;
    atlasContextualSteps?: import("./contextualBack").ContextualStep[];
    atlasReturnOrigin?: { href: string; index: number; session: string };
    atlasOwnerOrigin?: { recordKey: string; href: string };
  }
}
