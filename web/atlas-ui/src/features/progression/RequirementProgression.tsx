import {
  keepPreviousData,
  useInfiniteQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { Button, Segmented } from "antd";
import {
  lazy,
  Suspense,
  useCallback,
  useId,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import { isPrimaryActivation } from "../../app/navigation";
import type { ProgressionMode } from "../../app/progressionLocation";
import { useAtlasRouter } from "../../app/router";
import type {
  ProgressionGraphPageView,
  ProgressionPathDirection,
  ProgressionGraphNodeView,
  ProgressionEntryView,
  RecordNavigationView,
} from "../../generated/atlas";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { LoadingStatus } from "../../shared/ui/LoadingStatus";
import {
  ProgressionSectionJumps,
  ProgressionSubjectLink,
} from "../../shared/records/ProgressionSubjectLink";
import {
  flatPrerequisites,
  requirementPhrase,
} from "../../shared/records/RecordProgression";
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
  const incomingId = useId();
  const outgoingId = useId();
  const directions = [
    {
      id: incomingId,
      label: "Available through",
      available:
        overview.incoming.next_offset != null ||
        overview.incoming.links.some((link) => link.route.kind !== "reference"),
    },
    {
      id: outgoingId,
      label: "Leads to",
      available:
        overview.outgoing.next_offset != null ||
        overview.outgoing.links.length > 0 ||
        overview.outgoing.dependents.length > 0,
    },
  ].filter((direction) => direction.available);
  const references = overview.incoming.links.filter(
    (link) => link.route.kind === "reference",
  );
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
        <>
          <ProgressionSectionJumps sections={directions} />
          {references.length > 0 && (
            <section
              className="progression-subject-list__references"
              aria-label="Referenced records"
            >
              <h3>Referenced records</h3>
              <ul className="progression-finder__matches">
                {references.map(({ neighbor, route }) => (
                  <ConnectionRecord key={route.id} node={neighbor} />
                ))}
              </ul>
            </section>
          )}
          <div className="progression-subject-list">
            <Connections
              headingId={incomingId}
              direction="incoming"
              first={overview.incoming}
              overview={overview}
              generation={generation}
              onReload={onReload}
            />
            <Connections
              headingId={outgoingId}
              direction="outgoing"
              first={overview.outgoing}
              overview={overview}
              generation={generation}
              onReload={onReload}
            />
          </div>
        </>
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
  headingId,
  direction,
  first,
  overview,
  generation,
  onReload,
}: {
  headingId: string;
  direction: ProgressionPathDirection;
  first: ProgressionGraphPageView;
  overview: RequirementOverview;
  generation: string;
  onReload: () => void;
}) {
  const client = useQueryClient();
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
  const pages = query.data.pages;
  const links = pages.flatMap((page) =>
    page.links.filter(({ route }) => route.kind !== "reference"),
  );
  const dependents = pages.flatMap((page) => page.dependents);
  const repeated =
    links.length > 1 &&
    links.every(({ route }) => accessLabel(route) === accessLabel(links[0].route));
  const heading = direction === "incoming" ? "Available through" : "Leads to";
  const empty = links.length === 0 && dependents.length === 0;
  if (empty && !query.hasNextPage && !query.error)
    return (
      <section aria-label={heading} className="progression-subject-list__group">
        <h3 id={headingId} tabIndex={-1}>
          {heading}
        </h3>
        <p>No known connections.</p>
      </section>
    );
  return (
    <section aria-label={heading} className="progression-subject-list__group">
      <h3 id={headingId} tabIndex={-1}>
        {heading}
      </h3>
      {repeated && (
        <p className="progression-finder__meta">{accessLabel(links[0].route)}</p>
      )}
      <ul className="progression-finder__matches">
        {links.map(({ neighbor, route }) => (
          <ConnectionRecord
            key={route.id}
            node={neighbor}
            detail={repeated ? undefined : accessLabel(route)}
            notes={route.notes}
          />
        ))}
        {dependents.map((entry) => (
          <DependentRecord key={entry.navigation.record_key} entry={entry} />
        ))}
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
          {direction === "incoming"
            ? "Show more ways to get it"
            : "Show more connections"}
        </Button>
      )}
    </section>
  );
}

function ReadRecord({ navigation }: { navigation: RecordNavigationView }) {
  const onReference = useReferenceRecordNavigation();
  return (
    <AtlasLink
      {...recordDestination({
        recordKey: navigation.record_key,
        selection: navigation,
      })}
      onClick={(event) => {
        if (!onReference || !isPrimaryActivation(event)) return;
        event.preventDefault();
        onReference(navigation.record_key, event.currentTarget, navigation);
      }}
    >
      Read record
    </AtlasLink>
  );
}

function ConnectionRecord({
  node,
  detail,
  notes,
}: {
  node: ProgressionGraphNodeView;
  detail?: string;
  notes?: string[];
}) {
  const metadata = [
    node.level != null ? `Level ${node.level}` : undefined,
    detail,
  ].filter(Boolean);
  return (
    <li className="progression-finder__match">
      <div className="progression-connection-title">
        <strong>
          <ProgressionSubjectLink subject={node.subject} label={node.label}>
            {node.label}
          </ProgressionSubjectLink>
        </strong>
        {node.navigation && <ReadRecord navigation={node.navigation} />}
      </div>
      {metadata.length > 0 && (
        <span className="progression-finder__meta">{metadata.join(" · ")}</span>
      )}
      {notes?.map((note) => (
        <span className="progression-finder__meta" key={note}>
          {note}
        </span>
      ))}
    </li>
  );
}

function DependentRecord({ entry }: { entry: ProgressionEntryView }) {
  const others = entry.condensable_match
    ? flatPrerequisites(entry.requirements)?.filter(
        (item) => item.path !== entry.condensable_match,
      )
    : undefined;
  const conditions = others ?? entry.requirements;
  const alternative =
    entry.witnesses.length > 0 &&
    entry.witnesses.every((witness) => witness.alternative);
  return (
    <li className="progression-finder__match">
      <div className="progression-connection-title">
        <strong>
          <ProgressionSubjectLink
            subject={{ kind: "record", record_key: entry.navigation.record_key }}
            label={entry.title}
          >
            {entry.title}
          </ProgressionSubjectLink>
        </strong>
        <ReadRecord navigation={entry.navigation} />
      </div>
      {entry.level != null && (
        <span className="progression-finder__meta">Level {entry.level}</span>
      )}
      {conditions.length > 0 && (
        <span className="progression-finder__meta">
          <strong>{others ? "Also requires" : "Prerequisites"}</strong>{" "}
          {requirementPhrase(conditions, (item) => {
            const label = item.label + (item.link_suffix ?? "");
            const subject = item.subject_key
              ? { kind: "requirement" as const, key: item.subject_key }
              : item.navigation
                ? { kind: "record" as const, record_key: item.navigation.record_key }
                : undefined;
            return subject ? (
              <ProgressionSubjectLink subject={subject} label={label}>
                {label}
              </ProgressionSubjectLink>
            ) : (
              label
            );
          })}
        </span>
      )}
      {alternative && (
        <span className="progression-finder__meta">Alternative prerequisite</span>
      )}
    </li>
  );
}
