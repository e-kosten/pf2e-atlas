import {
  keepPreviousData,
  useInfiniteQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { Button } from "antd";
import { lazy, Suspense, useCallback, useId, useLayoutEffect, useRef } from "react";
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
import {
  isArtifactGenerationChanged,
  boundReferenceMeta,
} from "../../shared/queries/referenceQueries";
import { LoadingStatus } from "../../shared/ui/LoadingStatus";
import {
  ProgressionReadLink,
  ProgressionRelationshipTitle,
} from "../../shared/records/ProgressionRelationship";
import {
  ProgressionModeControl,
  type WorkspaceProgressionLayout,
  type WorkspaceProgressionMode,
} from "../../shared/records/ProgressionModeControl";
import { ProgressionError } from "../../shared/records/ProgressionError";
import {
  ProgressionSectionJumps,
  ProgressionSubjectLink,
} from "../../shared/records/ProgressionSubjectLink";
import {
  flatPrerequisites,
  requirementPhrase,
} from "../../shared/records/progressionRequirementPresentation";
import { accessLabel } from "../../shared/records/progressionGraphPresentation";
import {
  followProgressionVisit,
  retainProgressionVisit,
  scopeProgressionVisit,
  progressionVisitKey,
} from "../../shared/records/progressionVisit";
import { useRecordReadingVisit } from "../../shared/records/recordExploreLocation";
import { recordNavigationIdentity } from "../../shared/records/recordNavigationIdentity";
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
  transition,
  onReload,
  renderLayout,
}: {
  generation: string;
  overview: RequirementOverview;
  visit: string;
  transition: WorkspaceProgressionMode;
  onReload: () => void;
  renderLayout: WorkspaceProgressionLayout;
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
  const { mode, pending, error, onGraphPrepared } = transition;
  const staging = mode === "list" && Boolean(onGraphPrepared);
  useLayoutEffect(() => {
    const scroll = getScroller();
    const offset = client.getQueryData<Partial<Record<ProgressionMode, number>>>(
      progressionVisitKey(graphVisit, generation, subject, "view"),
    )?.[mode];
    if (scroll && offset !== undefined) scroll.scrollTop = offset;
  }, [client, getScroller, mode, graphVisit, generation, subject]);
  function changeView(next: ProgressionMode, recoveryTrigger?: HTMLElement) {
    transition.request(
      next,
      () => {
        const scrollTop = getScroller()?.scrollTop;
        client.setQueryData<Partial<Record<ProgressionMode, number>>>(
          progressionVisitKey(graphVisit, generation, subject, "view"),
          (previous) => ({ ...previous, [mode]: scrollTop }),
        );
      },
      undefined,
      recoveryTrigger,
    );
  }

  return renderLayout(
    <ProgressionModeControl
      mode={mode}
      pending={pending}
      onChange={changeView}
      onCancel={transition.cancel}
    />,
    <div className="record-progression__view" data-mode={mode} ref={surface}>
      {error != null && (
        <ProgressionError
          error={error}
          retry={transition.retry}
          onReload={onReload}
          reloadLabel="Refresh reference data"
        />
      )}
      {mode === "list" && (
        <div className="record-progression record-progression__compact-rows">
          <ProgressionSectionJumps sections={directions} />
          {references.length > 0 && (
            <section
              className="progression-subject-list__references"
              aria-label="Referenced records"
            >
              <h2>Referenced records</h2>
              <ul className="record-progression__relations">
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
        </div>
      )}
      {(staging || mode === "graph") && (
        <Suspense
          fallback={
            staging ? null : <LoadingStatus label="Loading progression graph…" />
          }
        >
          <RequirementGraph
            workspace
            generation={generation}
            overview={overview}
            visit={graphVisit}
            onFollow={(graph) =>
              followProgressionVisit(
                router,
                client,
                { readingVisit, workspaceVisit: visit, generation, subject },
                { graph },
              )
            }
            surface={surface}
            getScroller={getScroller}
            onReload={onReload}
            reloadLabel="Refresh reference data"
            onList={(event) => changeView("list", event.currentTarget)}
            onPrepared={onGraphPrepared}
          />
        </Suspense>
      )}
    </div>,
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
  const queryKey = ["progression-subject-list", generation, key, direction];
  const query = useInfiniteQuery({
    queryKey,
    meta: boundReferenceMeta(generation),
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
  const pages = isArtifactGenerationChanged(query.error) ? [] : query.data.pages;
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
        <h2 id={headingId} tabIndex={-1}>
          {heading}
        </h2>
        <p>No known connections.</p>
      </section>
    );
  return (
    <section
      aria-label={heading}
      className="progression-subject-list__group"
      data-progression-pages={JSON.stringify(queryKey)}
    >
      <h2 id={headingId} tabIndex={-1}>
        {heading}
      </h2>
      {repeated && (
        <p className="progression-finder__meta">{accessLabel(links[0].route)}</p>
      )}
      <ul className="record-progression__relations">
        {links.map(({ neighbor, route }) => (
          <ConnectionRecord
            key={route.id}
            node={neighbor}
            detail={repeated ? undefined : accessLabel(route)}
            notes={route.notes}
            source={route.evidence ?? undefined}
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
          size="small"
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

function ReadRecord({
  navigation,
  label,
  evidence,
}: {
  navigation: RecordNavigationView;
  label: string;
  evidence?: boolean;
}) {
  const onReference = useReferenceRecordNavigation();
  return (
    <ProgressionReadLink
      navigation={navigation}
      label={label}
      evidence={evidence}
      onClick={(event) => {
        if (!onReference || !isPrimaryActivation(event)) return;
        event.preventDefault();
        onReference(navigation.record_key, event.currentTarget, navigation);
      }}
    />
  );
}

function ConnectionRecord({
  node,
  detail,
  notes,
  source,
}: {
  node: ProgressionGraphNodeView;
  detail?: string;
  notes?: string[];
  source?: RecordNavigationView;
}) {
  const read = node.navigation;
  const distinctSource =
    source &&
    (!read ||
      recordNavigationIdentity(source.record_key, source) !==
        recordNavigationIdentity(read.record_key, read));
  const metadata = [
    node.level != null ? `Level ${node.level}` : undefined,
    detail,
  ].filter(Boolean);
  return (
    <li className="record-progression__relation">
      <div className="record-progression__identity">
        <ProgressionRelationshipTitle
          actions={
            <>
              {read && <ReadRecord navigation={read} label={`Read ${node.label}`} />}
              {distinctSource && (
                <ReadRecord
                  navigation={source}
                  label={`Read source for ${node.label}`}
                  evidence
                />
              )}
            </>
          }
        >
          <ProgressionSubjectLink subject={node.subject} label={node.label}>
            {node.label}
          </ProgressionSubjectLink>
        </ProgressionRelationshipTitle>
        {(metadata.length > 0 || Boolean(notes?.length)) && (
          <div className="record-progression__meta">
            {[...metadata, ...(notes ?? [])].join(" · ")}
          </div>
        )}
      </div>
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
    <li className="record-progression__relation">
      <div className="record-progression__identity">
        <ProgressionRelationshipTitle
          actions={
            <ReadRecord navigation={entry.navigation} label={`Read ${entry.title}`} />
          }
        >
          <ProgressionSubjectLink
            subject={{ kind: "record", record_key: entry.navigation.record_key }}
            label={entry.title}
          >
            {entry.title}
          </ProgressionSubjectLink>
        </ProgressionRelationshipTitle>
        {entry.level != null && (
          <div className="record-progression__meta">Level {entry.level}</div>
        )}
        {conditions.length > 0 && (
          <div className="record-progression__meta">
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
          </div>
        )}
        {alternative && (
          <div className="record-progression__meta">Alternative prerequisite</div>
        )}
      </div>
    </li>
  );
}
