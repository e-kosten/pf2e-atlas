import {
  ProgressionListContinuation,
  listTarget,
  type ListTarget,
  ProgressionListLayout,
  ProgressionListSection,
} from "../../shared/records/ProgressionListLayout";
import {
  keepPreviousData,
  useInfiniteQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { useState, lazy, Suspense, useCallback, useLayoutEffect, useRef } from "react";
import {
  accessSection,
  groupedSections,
  sectionTitles,
} from "../../shared/records/progressionSections";
import { isPrimaryActivation } from "../../app/navigation";
import type { ProgressionMode } from "../../app/progressionLocation";
import { useAtlasRouter } from "../../app/router";
import type {
  ProgressionGraphPageView,
  ProgressionPathDirection,
  ProgressionPathAccessView,
  ProgressionSubjectView,
  ProgressionEntryView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  boundReferenceMeta,
} from "../../shared/queries/referenceQueries";
import { LoadingStatus } from "../../shared/ui/LoadingStatus";
import {
  ProgressionReadLink,
  ProgressionRelationshipIdentity,
} from "../../shared/records/ProgressionRelationship";
import { progressionLevelFacts } from "../../shared/records/progressionAccessPresentation";
import {
  ProgressionModeControl,
  type WorkspaceProgressionLayout,
  type WorkspaceProgressionMode,
} from "../../shared/records/ProgressionModeControl";
import { ProgressionError } from "../../shared/records/ProgressionError";
import { ProgressionSubjectLink } from "../../shared/records/ProgressionSubjectLink";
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
import { useReferenceRecordNavigation } from "../../shared/records/ReferenceHelp";
import {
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
  const [target, setTarget] = useState<ListTarget>();
  // Only the graph staged for this switch should consume the List jump.
  if (mode === "graph" && target) setTarget(undefined);

  function changeView(next: ProgressionMode, recoveryTrigger?: HTMLElement) {
    const saved = client.getQueryData<{ frame?: unknown }>(
      progressionVisitKey(graphVisit, generation, subject, "graph"),
    );
    setTarget(
      next === "graph" && mode === "list"
        ? listTarget(surface.current, getScroller(), !!saved?.frame)
        : undefined,
    );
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
        <ProgressionListLayout
          queryKey={[
            "progression-subject-list",
            generation,
            subject.kind === "requirement" ? subject.key : "",
          ]}
        >
          <div className="record-progression record-progression__compact-rows">
            {references.length > 0 && (
              <ProgressionListSection
                title="Referenced records"
                sectionKey="referenced_record"
              >
                <ul className="record-progression__relations">
                  {references.map(({ neighbor, route }) => (
                    <ConnectionRecord
                      key={JSON.stringify([neighbor.subject, route.id])}
                      node={neighbor}
                    />
                  ))}
                </ul>
              </ProgressionListSection>
            )}
            {(["incoming", "outgoing"] as const).map((direction) => (
              <Connections
                key={direction}
                direction={direction}
                first={overview[direction]}
                overview={overview}
                generation={generation}
                onReload={onReload}
              />
            ))}
          </div>
        </ProgressionListLayout>
      )}
      {(staging || mode === "graph") && (
        <Suspense
          fallback={
            staging ? null : <LoadingStatus label="Loading progression graph…" />
          }
        >
          <RequirementGraph
            listTarget={target}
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
  const groups = groupedSections(links, ({ route }) =>
    accessSection(route, direction === "incoming"),
  );
  const settledEmpty =
    !links.length && !dependents.length && !query.hasNextPage && !query.error;
  const pagesKey = JSON.stringify(queryKey);
  return (
    <>
      {settledEmpty && (
        <ProgressionListSection
          title={
            direction === "incoming"
              ? sectionTitles.providers
              : sectionTitles.required_by
          }
          navigable={false}
        >
          <p>No known connections.</p>
        </ProgressionListSection>
      )}
      {groups.map((group) => (
        <ProgressionListSection
          key={group.key}
          sectionKey={group.key}
          title={group.title}
          pages={pagesKey}
        >
          <ul className="record-progression__relations">
            {group.rows.map(({ neighbor, route }) => (
              <ConnectionRecord
                key={JSON.stringify([neighbor.subject, route.id])}
                node={neighbor}
                route={route}
              />
            ))}
          </ul>
        </ProgressionListSection>
      ))}
      {!!dependents.length && (
        <ProgressionListSection
          title={sectionTitles.required_by}
          sectionKey="required_by"
          pages={pagesKey}
        >
          <ul className="record-progression__relations">
            {dependents.map((entry) => (
              <DependentRecord key={entry.navigation.record_key} entry={entry} />
            ))}
          </ul>
        </ProgressionListSection>
      )}
      <ProgressionListContinuation
        error={query.error}
        errorTitle="Progression connections could not load"
        retry={() => void query.fetchNextPage()}
        onReload={onReload}
        reloadLabel="Refresh reference data"
        more={
          query.hasNextPage
            ? {
                label:
                  direction === "incoming"
                    ? "Show more ways to get it"
                    : "Show more connections",
                loading: query.isFetchingNextPage,
                activate: () => void query.fetchNextPage(),
              }
            : undefined
        }
      />
    </>
  );
}

function ReadRecord({
  navigation,
  label,
}: {
  navigation: RecordNavigationView;
  label: string;
}) {
  const onReference = useReferenceRecordNavigation();
  return (
    <ProgressionReadLink
      navigation={navigation}
      label={label}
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
  route,
}: {
  node: ProgressionSubjectView;
  route?: ProgressionPathAccessView;
}) {
  return (
    <li className="record-progression__relation">
      <ProgressionRelationshipIdentity
        title={
          <ProgressionSubjectLink subject={node.subject} label={node.label}>
            {node.label}
          </ProgressionSubjectLink>
        }
        actions={
          node.navigation && (
            <ReadRecord navigation={node.navigation} label={`Read ${node.label}`} />
          )
        }
        level={node.level}
        facts={route && [accessLabel(route), ...progressionLevelFacts(route)]}
        metadata={route?.notes?.join(" · ")}
      />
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
      <ProgressionRelationshipIdentity
        title={
          <ProgressionSubjectLink
            subject={{ kind: "record", record_key: entry.navigation.record_key }}
            label={entry.title}
          >
            {entry.title}
          </ProgressionSubjectLink>
        }
        actions={
          <ReadRecord navigation={entry.navigation} label={`Read ${entry.title}`} />
        }
        level={entry.level}
      >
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
      </ProgressionRelationshipIdentity>
    </li>
  );
}
