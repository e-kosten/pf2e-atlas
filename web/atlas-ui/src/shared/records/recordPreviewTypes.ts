import type { RecordDetailView } from "../../generated/atlas";
import type { RecordReferenceHandler, RecordReferenceOrigin } from "./PreparedContent";

export type RecordPreviewAnchor = HTMLElement;

export type RecordPreviewContentProps = {
  destination: import("../../generated/atlas").ReferenceDestinationView;
  definition?: import("../../generated/atlas").DefinitionDetailView;
  help?: import("../../generated/atlas").ReferenceHelpView;
  onHelp?: import("./ReferenceHelp").ReferenceHelpHandler;
  actions?: import("react").ReactNode;
  readingContext?: import("react").ReactNode;
  context?: "reference" | "encounter";
  visibleOwnerRecordKey?: string;
  readingHistory?: {
    address: string;
    restoringHistory: boolean;
    canGoBack: boolean;
    onBack: () => void;
    restore: { scroll: number; focusHref?: string; focusRegion?: "header" | "body" };
  };
  requestedNavigation?: import("../../generated/atlas").RecordNavigationView;
  landing?: import("../../generated/atlas").RecordNavigationView;
  detail: RecordDetailView | undefined;
  loading: boolean;
  error?: Error | null;
  onRetry?: () => void;
  onReload?: () => void;
  reloadLabel?: string;
  retryLabel?: string;
  onClose: () => void;
  onNavigateAway?: () => void;
  origin?: RecordReferenceOrigin;
  restoreAnchorFocus?: boolean;
  fallbackFocus?: () => HTMLElement | null | undefined;
  onReference: RecordReferenceHandler;
  onRankChange?: (rank: number | undefined) => void;
};
