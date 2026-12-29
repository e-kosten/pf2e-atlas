import type { AtlasRouter, AtlasSection } from "./router";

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
