import { useRouter } from "@tanstack/react-router";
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
}: {
  route: ReturnType<typeof searchDestination>;
  children: ReactNode;
  summary?: ReactNode;
  browseSort?: BrowseResultSort;
  disabled?: boolean;
}) {
  const atlasRouter = useRouter();
  return (
    <div className="record-explore__search-toolbar">
      {summary && <span className="record-explore__search-summary">{summary}</span>}
      <Button
        type="default"
        disabled={disabled}
        icon={<Search size={16} />}
        href={destinationHref(route, atlasRouter)}
        onClick={(event) => {
          if (!isPrimaryActivation(event)) return;
          event.preventDefault();
          navigateDestination(route, { searchBrowseSort: browseSort }, atlasRouter);
        }}
      >
        {children}
      </Button>
    </div>
  );
}
