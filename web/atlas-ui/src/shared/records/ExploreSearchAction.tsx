import { useAtlasRouter } from "../../app/router";
import { Button } from "antd";
import { Search } from "lucide-react";
import type { ReactNode } from "react";
import { searchDestination } from "../../app/destinations";
import type { BrowseResultSort } from "../filters/searchState";
import {
  destinationHref,
  isPrimaryActivation,
  navigateDestination,
} from "../../app/navigation";

/** A preview's main action continues its scope in the full search workspace. */
export function ExploreSearchAction({
  route,
  children,
  summary,
  browseSort,
  disabled = false,
  dismissReadingOverlays = false,
}: {
  route: ReturnType<typeof searchDestination>;
  children: ReactNode;
  summary?: ReactNode;
  browseSort?: BrowseResultSort;
  disabled?: boolean;
  dismissReadingOverlays?: boolean;
}) {
  const atlasRouter = useAtlasRouter();
  return (
    <div className="record-explore__search-toolbar">
      {summary && <span className="record-explore__search-summary">{summary}</span>}
      <Button
        type="default"
        disabled={disabled}
        icon={<Search size={16} />}
        href={destinationHref(route)}
        onClick={(event) => {
          if (!isPrimaryActivation(event)) return;
          event.preventDefault();
          navigateDestination(
            route,
            { searchBrowseSort: browseSort, dismissReadingOverlays },
            atlasRouter,
          );
        }}
      >
        {children}
      </Button>
    </div>
  );
}
