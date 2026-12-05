import { Typography } from "antd";
import type { ReactNode } from "react";
import { searchDestination } from "../../app/destinations";
import {
  destinationHref,
  isPrimaryActivation,
  navigateDestination,
} from "../../app/navigation";
import { useAtlasRouter } from "../../app/router";
import type { QueryPredicate } from "../../generated/atlas";
import {
  DEFAULT_SEARCH_STATE,
  searchStateQueryString,
  type BrowseResultSort,
} from "../filters/searchState";
import { useSearchProfile } from "../search/SearchProfileContext";

const referenceBrowseSort: BrowseResultSort = {
  kind: "attributes",
  rules: [{ field: "level", direction: "asc" }],
};

export function RecordBrowseLink({
  predicate,
  children,
}: {
  predicate: QueryPredicate;
  children: ReactNode;
}) {
  const profile = useSearchProfile();
  const router = useAtlasRouter();
  const route = searchDestination({
    query: searchStateQueryString(
      { ...DEFAULT_SEARCH_STATE, filter: predicate, sort: referenceBrowseSort },
      profile.id ?? profile.pendingUrlProfile,
    ),
  });
  return (
    <Typography.Link
      href={destinationHref(route)}
      onClick={(event) => {
        if (!isPrimaryActivation(event)) return;
        event.preventDefault();
        void navigateDestination(
          route,
          { searchBrowseSort: referenceBrowseSort, dismissReadingOverlays: true },
          router,
        );
      }}
    >
      {children}
    </Typography.Link>
  );
}
