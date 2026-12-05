import {
  keepPreviousData,
  useInfiniteQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { Button, Segmented } from "antd";
import { BookOpen } from "lucide-react";
import { lazy, Suspense, useCallback, useLayoutEffect, useRef, useState } from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { progressionDestination, recordDestination } from "../../app/destinations";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import type { ProgressionMode } from "../../app/progressionLocation";
import { useAtlasRouter } from "../../app/router";
import type {
  ProgressionGraphPageView,
  ProgressionPathDirection,
  RecordNavigationView,
} from "../../generated/atlas";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { LoadingStatus } from "../../shared/ui/LoadingStatus";
import { InlineIconLink } from "../../shared/ui/actions/InlineAction";
import {
  branchChoices,
  graphNodeItem,
  graphSubject,
} from "../../shared/records/progressionGraphModel";
import { accessLabel } from "../../shared/records/progressionGraphPresentation";
import {
  followProgressionVisit,
  retainProgressionVisit,
  scopeProgressionVisit,
} from "../../shared/records/progressionVisit";
import { useRecordReadingVisit } from "../../shared/records/recordExploreLocation";
import { useReferenceRecordNavigation } from "../../shared/records/ReferenceHelp";
import {
  progressionNeedsReload,
  requirementConnectionsQuery,
  type RequirementOverview,
} from "../../shared/records/recordExploreQueries";

const RequirementGraph = lazy(() =>
  import("../../shared/records/ProgressionGraph").then((module) => ({
    default: module.RequirementProgressionGraph,
  })),
);

export function RequirementProgression({
  generation,
  overview,
  visit,
  mode,
  onModeChange,
  onReload,
}: {
  generation: string;
  overview: RequirementOverview;
  visit: string;
  mode: ProgressionMode;
  onModeChange: (next: ProgressionMode) => void;
  onReload: () => void;
}) {
  const router = useAtlasRouter();
  const client = useQueryClient();
  const readingVisit = useRecordReadingVisit();
  const graphVisit = scopeProgressionVisit(router, visit);
  const subject = overview.node.subject;
  useLayoutEffect(
    () => retainProgressionVisit(router, client, graphVisit, generation, subject),
    [router, client, graphVisit, generation, subject],
  );
  const surface = useRef<HTMLDivElement>(null);
  const getScroller = useCallback(
    () => surface.current?.closest(".progression-page__main") ?? null,
    [],
  );
  const [preparing, setPreparing] = useState(false);
  const prepared = useCallback(() => {
    if (!preparing) return;
    setPreparing(false);
    onModeChange("graph");
  }, [onModeChange, preparing]);
  const showList = useCallback(() => {
    setPreparing(false);
    onModeChange("list");
  }, [onModeChange]);
  function changeView(next: ProgressionMode) {
    if (next === "list") showList();
    else if (mode !== "graph") setPreparing(true);
  }

  return (
    <div
      className="record-progression__view"
      data-mode={preparing ? "graph" : mode}
      ref={surface}
    >
      <div className="record-progression__mode">
        <Segmented<ProgressionMode>
          aria-label="Progression view"
          value={preparing ? "graph" : mode}
          options={[
            { label: "List", value: "list" },
            { label: "Graph", value: "graph" },
          ]}
          onChange={changeView}
        />
        {preparing && (
          <LoadingStatus label="Loading progression graph…" showLabel={false} />
        )}
      </div>
      {mode === "list" && (
        <div className="progression-subject-list">
          <Connections
            direction="incoming"
            first={overview.incoming}
            overview={overview}
            generation={generation}
            onReload={onReload}
          />
          <Connections
            direction="outgoing"
            first={overview.outgoing}
            overview={overview}
            generation={generation}
            onReload={onReload}
          />
        </div>
      )}
      {(preparing || mode === "graph") && (
        <Suspense
          fallback={
            preparing ? null : <LoadingStatus label="Loading progression graph…" />
          }
        >
          <RequirementGraph
            workspace
            generation={generation}
            overview={overview}
            visit={graphVisit}
            onFollow={(seed) =>
              followProgressionVisit(router, readingVisit, visit, seed)
            }
            surface={surface}
            getScroller={getScroller}
            onReload={onReload}
            reloadLabel="Refresh reference data"
            onList={showList}
            onPrepared={preparing ? prepared : undefined}
          />
        </Suspense>
      )}
    </div>
  );
}

function Connections({
  direction,
  first,
  overview,
  generation,
  onReload,
}: {
  direction: ProgressionPathDirection;
  first: ProgressionGraphPageView;
  overview: RequirementOverview;
  generation: string;
  onReload: () => void;
}) {
  const client = useQueryClient();
  const onReference = useReferenceRecordNavigation();
  const subject = overview.node.subject;
  const key = subject.kind === "requirement" ? subject.key : "";
  const query = useInfiniteQuery({
    queryKey: ["progression-subject-list", generation, key, direction],
    initialPageParam: 0,
    initialData: { pages: [first], pageParams: [0] },
    placeholderData: keepPreviousData,
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ pageParam }) =>
      pageParam === 0
        ? first
        : (
            await client.fetchQuery(
              requirementConnectionsQuery(key, generation, direction, pageParam),
            )
          ).result.page,
    getNextPageParam: (page) => page.next_offset ?? undefined,
  });
  const current = graphNodeItem(overview.node);
  const groups = query.data.pages.flatMap((page, index) => [
    ...branchChoices(current, {
      kind: "graph",
      subject,
      direction,
      offset: query.data.pageParams[index] as number,
      page,
    }),
  ]);
  const heading = direction === "incoming" ? "Available through" : "Leads to";
  return (
    <section aria-label={heading} className="progression-subject-list__group">
      <h3>{heading}</h3>
      {groups.length === 0 && <p>No known connections.</p>}
      <ul className="progression-finder__matches">
        {groups.map((choice) => {
          const candidate = graphSubject(choice.item);
          const navigation = choice.item.navigation;
          return (
            <li className="progression-finder__match" key={choice.id}>
              <strong>
                {candidate ? (
                  <AtlasLink {...progressionDestination(candidate)}>
                    {choice.label}
                  </AtlasLink>
                ) : (
                  choice.label
                )}
                {navigation && (
                  <InlineIconLink
                    href={recordDestinationHref(navigation)}
                    label={`Read ${choice.item.linkLabel ?? choice.item.label}`}
                    icon={<BookOpen aria-hidden="true" />}
                    onClick={(event) => {
                      if (!onReference || !isPrimaryActivation(event)) return;
                      event.preventDefault();
                      onReference(
                        navigation.record_key,
                        event.currentTarget,
                        navigation,
                      );
                    }}
                  />
                )}
              </strong>
              <span className="progression-finder__meta">
                {choice.kind === "access"
                  ? accessLabel(choice.route)
                  : choice.requirementLabel}
              </span>
            </li>
          );
        })}
      </ul>
      {query.error && (
        <ErrorNotice
          title="Progression connections could not load"
          error={query.error}
          action={
            <Button
              onClick={() =>
                progressionNeedsReload(query.error)
                  ? onReload()
                  : void query.fetchNextPage()
              }
            >
              {progressionNeedsReload(query.error) ? "Refresh reference data" : "Retry"}
            </Button>
          }
        />
      )}
      {query.hasNextPage && !query.error && (
        <Button
          loading={query.isFetchingNextPage}
          onClick={() => void query.fetchNextPage()}
        >
          Show more
        </Button>
      )}
    </section>
  );
}

function recordDestinationHref(navigation: RecordNavigationView) {
  return destinationHref(
    recordDestination({ recordKey: navigation.record_key, selection: navigation }),
  );
}
