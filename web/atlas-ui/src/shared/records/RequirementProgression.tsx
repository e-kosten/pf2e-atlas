import { ProgressionAccessRows, type GroupState } from "./ProgressionAccessRows";
import { recordCaptions, type RecordCaption } from "./progressionRecordIdentity";
import { progressionScroller } from "./progressionScroller";
import {
  ProgressionListContinuation,
  listTarget,
  type ListTarget,
  ProgressionListCount,
  ProgressionListLayout,
  ProgressionListSection,
} from "./ProgressionListLayout";
import {
  useQuery,
  keepPreviousData,
  useInfiniteQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { useState, lazy, Suspense, useCallback, useLayoutEffect, useRef } from "react";
import {
  presentation,
  accessSection,
  groupedSections,
  sectionTitles,
} from "./progressionSections";

import type { ProgressionMode } from "../../app/progressionLocation";
import { useAtlasRouter } from "../../app/router";
import type {
  ProgressionGraphPageView,
  ProgressionGraphLinkView,
  ProgressionPathDirection,
  ProgressionPathAccessView,
  ProgressionSubjectView,
  ProgressionEntryView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  boundReferenceMeta,
} from "../queries/referenceQueries";
import { LoadingStatus } from "../ui/LoadingStatus";
import { ReadRecord, ProgressionRelationshipIdentity } from "./ProgressionRelationship";
import {
  inheritedTiming,
  progressionLevelFacts,
} from "./progressionAccessPresentation";
import {
  ProgressionModeControl,
  type WorkspaceProgressionLayout,
  type WorkspaceProgressionMode,
} from "./ProgressionModeControl";
import { ProgressionError } from "./ProgressionError";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import {
  flatPrerequisites,
  attributeAndSkills,
  requirementPhrase,
} from "./progressionRequirementPresentation";
import { accessLabel } from "./progressionGraphPresentation";
import {
  progressionVisitQueryOptions,
  followProgressionVisit,
  retainProgressionVisit,
  scopeProgressionVisit,
  progressionVisitKey,
} from "./progressionVisit";
import { useRecordReadingVisit } from "./recordExploreLocation";

import {
  requirementConnectionsQuery,
  type RequirementOverview,
} from "./recordExploreQueries";

import { CompanionContext } from "./CompanionContext";
const RequirementGraph = lazy(() =>
  import("./ProgressionGraph").then((module) => ({
    default: module.RequirementProgressionGraph,
  })),
);

export function RequirementProgression({
  generation,
  fillPane,
  reloadLabel,
  overview,
  visit,
  transition,
  onReload,
  renderLayout,
}: {
  generation: string;
  fillPane: boolean;
  reloadLabel: string;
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
  const expandedKey = progressionVisitKey(graphVisit, generation, subject, "expanded");
  const { data: expanded } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: expandedKey,
    queryFn: () => [] as string[],
    initialData: [] as string[],
    enabled: false,
  });
  const expansion = {
    expanded,
    setExpanded: (key: string, open: boolean) => {
      transition.cancel();
      client.setQueryData<string[]>(expandedKey, (prior = []) =>
        open ? [...new Set([...prior, key])] : prior.filter((x) => x !== key),
      );
    },
  };
  useLayoutEffect(
    () => retainProgressionVisit(router, client, graphVisit, generation, subject),
    [router, client, graphVisit, generation, subject],
  );
  const surface = useRef<HTMLDivElement>(null);
  const references = overview.incoming.links.filter(
    (link) => link.route.kind === "reference",
  );
  const getScroller = useCallback(() => progressionScroller(surface.current), []);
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
          reloadLabel={reloadLabel}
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
            {(["incoming", "outgoing"] as const).map((direction) => {
              // Rank steps always lead the first page of each direction.
              const steps = overview[direction].links.filter(
                ({ route }) => route.kind === "rank_increase",
              );
              if (!steps.length) return null;
              const { key, title } = accessSection(
                steps[0].route,
                direction === "incoming",
              );
              return (
                <ProgressionListSection key={key} title={title} sectionKey={key}>
                  <ul className="record-progression__relations">
                    {steps.map(({ neighbor, route }) => (
                      <ConnectionRecord
                        key={route.id}
                        node={neighbor}
                        routes={[route]}
                      />
                    ))}
                  </ul>
                </ProgressionListSection>
              );
            })}
            {(["incoming", "outgoing"] as const).map((direction) => (
              <Connections
                key={direction}
                direction={direction}
                expansion={expansion}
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
            workspace={fillPane}
            generation={generation}
            overview={overview}
            visit={graphVisit}
            onFollow={(graph) =>
              transition.follow
                ? transition.follow({ graph })
                : followProgressionVisit(
                    router,
                    client,
                    { readingVisit, workspaceVisit: visit, generation, subject },
                    { graph },
                  )
            }
            surface={surface}
            getScroller={getScroller}
            onReload={onReload}
            reloadLabel={reloadLabel}
            onList={(event) => changeView("list", event.currentTarget)}
            onPrepared={onGraphPrepared}
          />
        </Suspense>
      )}
    </div>,
  );
}

function Connections({
  expansion,
  direction,
  first,
  overview,
  generation,
  onReload,
}: {
  expansion: Pick<GroupState, "expanded" | "setExpanded">;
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
  const links = pages.flatMap((page, index) =>
    page.links.filter(
      ({ route }) =>
        route.kind !== "reference" && (index > 0 || route.kind !== "rank_increase"),
    ),
  );
  const dependents = pages.flatMap((page) => page.dependents);
  const groups = groupedSections(links, ({ route }) =>
    accessSection(route, direction === "incoming"),
  ).map((group) => ({ ...group, rows: providerRows(group.rows) }));
  const settledEmpty =
    !pages.some((page) => page.links.length) &&
    !dependents.length &&
    !query.hasNextPage &&
    !query.error;
  if (
    settledEmpty &&
    direction === "incoming" &&
    (overview.attribute ||
      overview.outgoing.links.length ||
      overview.outgoing.dependents.length)
  )
    return null;
  if (
    settledEmpty &&
    direction === "outgoing" &&
    (overview.incoming.links.length || overview.incoming.dependents.length)
  )
    return null;
  const pagesKey = JSON.stringify(queryKey);
  const captionFor = recordCaptions(
    links.map((link) => link.neighbor),
    overview.node,
  );
  const dependentCaption = recordCaptions(
    dependents.map((e) => ({ ...e, label: e.title })),
    overview.node,
  );
  const partial = query.hasNextPage || !!query.error || query.isFetching;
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
          <p>
            {overview.attribute
              ? "No records require " + overview.node.label + "."
              : "No known connections."}
          </p>
        </ProgressionListSection>
      )}
      {groups.map((group) => (
        <ProgressionListSection
          key={group.key}
          sectionKey={group.key}
          title={group.title}
          pages={pagesKey}
        >
          {direction === "incoming" && (
            <ProgressionListCount
              section={group.key}
              count={group.rows.length}
              partial={partial}
            />
          )}
          <ProgressionAccessRows
            className="record-progression__relations"
            items={group.rows}
            state={
              direction === "incoming"
                ? {
                    ...expansion,
                    scope: group.key,
                    partial,
                  }
                : undefined
            }
            rowKey={({ neighbor, routes }) =>
              JSON.stringify([neighbor.subject, routes[0].id])
            }
            describe={({ neighbor, routes }) => ({
              identity: neighbor.identity,
              label: neighbor.label,
              routes,
              route: routes[0],
            })}
            renderRow={({ neighbor, routes }, onFocus, bucket) => (
              <ConnectionRecord
                key={JSON.stringify([neighbor.subject, routes[0].id])}
                node={neighbor}
                caption={captionFor(neighbor, bucket?.mixedKinds)}
                onFocus={onFocus}
                routes={routes}
              />
            )}
          />
        </ProgressionListSection>
      ))}
      {!!dependents.length && (
        <ProgressionListSection
          title={
            overview.attribute && !query.hasNextPage && !query.error
              ? dependents.length + (dependents.length === 1 ? " record" : " records")
              : sectionTitles.required_by
          }
          sectionKey="required_by"
          pages={pagesKey}
        >
          {!overview.attribute && (
            <ProgressionListCount
              section="required_by"
              count={dependents.length}
              partial={partial}
            />
          )}
          <ul className="record-progression__relations">
            {dependents.map((entry) => (
              <DependentRecord
                key={entry.navigation.record_key}
                entry={entry}
                caption={dependentCaption({ ...entry, label: entry.title })}
              />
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
                    ? groups.every(
                        (group) =>
                          group.kind === "providers" || group.kind === "skill_choices",
                      )
                      ? "Show more ways to get it"
                      : "Show more incoming connections"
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

function providerRows(links: readonly ProgressionGraphLinkView[]) {
  type Row = { neighbor: ProgressionSubjectView; routes: ProgressionPathAccessView[] };
  const rows: Row[] = [];
  const providers = new Map<string, Row>();
  for (const { neighbor, route } of links) {
    const key =
      route.kind === "effect" &&
      route.outcome.effect.kind === "proficiency" &&
      neighbor.subject.kind === "record"
        ? neighbor.subject.record_key
        : undefined;
    const existing = key && providers.get(key);
    if (existing) existing.routes.push(route);
    else {
      const row = { neighbor, routes: [route] };
      rows.push(row);
      if (key) providers.set(key, row);
    }
  }
  return rows;
}

function ConnectionRecord({
  caption,
  onFocus,
  node,
  routes = [],
}: {
  node: ProgressionSubjectView;
  caption?: RecordCaption;
  onFocus?: () => void;
  routes?: ProgressionPathAccessView[];
}) {
  // Keep a step's level next to its own conditions when one provider
  // reaches the same rank through different picks or at different times.
  const shared = new Set(
    routes[0]?.notes?.filter((note) =>
      routes.every((route) => route.notes?.includes(note)),
    ),
  );
  const facts = routes.flatMap((route) => {
    if (route.kind === "companion_access") return [];
    if (!presentation(route))
      return [accessLabel(route), ...progressionLevelFacts(route)];
    const step = route.notes?.filter((note) => !shared.has(note)) ?? [];
    const inherited = inheritedTiming(route);
    if (inherited) step.unshift(inherited);
    else if ("level" in route && route.level != null && route.level !== node.level)
      step.unshift("Level " + route.level);
    return step.length ? [step.join(" · ")] : [];
  });
  return (
    <li
      className="record-progression__relation"
      onFocusCapture={onFocus}
      data-companion-provider={routes[0]?.kind === "companion_access" || undefined}
    >
      <ProgressionRelationshipIdentity
        title={
          <ProgressionSubjectLink
            subject={node.subject}
            label={node.label}
            accessibleLabel={
              caption?.disambiguates ? node.label + " · " + caption.text : undefined
            }
          >
            {node.label}
          </ProgressionSubjectLink>
        }
        actions={
          node.navigation && (
            <ReadRecord
              navigation={node.navigation}
              label={`Read ${node.label}${caption?.disambiguates ? " · " + caption.text : ""}`}
            />
          )
        }
        level={node.level}
        facts={[...new Set(caption ? [caption.text, ...facts] : facts)]}
        metadata={[...shared].join(" · ")}
      >
        {routes.map(
          (route) =>
            route.kind === "companion_access" && (
              <CompanionContext key={route.id} provider={route.companion_provider} />
            ),
        )}
      </ProgressionRelationshipIdentity>
    </li>
  );
}

function DependentRecord({
  entry,
  caption,
}: {
  entry: ProgressionEntryView;
  caption?: RecordCaption;
}) {
  const others = entry.condensable_match
    ? flatPrerequisites(entry.requirements)?.filter(
        (item) => item.path !== entry.condensable_match,
      )
    : undefined;
  const conditions = others ?? entry.requirements;
  const compact = attributeAndSkills(entry.requirements);
  const remaining =
    compact &&
    entry.witnesses.length === 1 &&
    entry.witnesses[0].path === compact.attribute.path &&
    !entry.witnesses[0].alternative &&
    !entry.witnesses[0].retain_requirement
      ? compact
      : undefined;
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
            accessibleLabel={
              caption?.disambiguates ? entry.title + " · " + caption.text : undefined
            }
          >
            {entry.title}
          </ProgressionSubjectLink>
        }
        actions={
          <ReadRecord
            navigation={entry.navigation}
            label={`Read ${entry.title}${caption?.disambiguates ? " · " + caption.text : ""}`}
          />
        }
        level={entry.level}
        facts={caption ? [caption.text] : undefined}
      >
        {remaining ? (
          <div className="record-progression__meta">
            <strong>Also requires</strong>{" "}
            {remaining.rank === "Trained"
              ? "training"
              : remaining.rank.toLowerCase() + " proficiency"}{" "}
            in {remaining.links}
          </div>
        ) : (
          conditions.length > 0 && (
            <div className="record-progression__meta">
              <strong>{others ? "Also requires" : "Prerequisites"}</strong>{" "}
              {requirementPhrase(conditions, (item) => {
                const label = item.label + (item.link_suffix ?? "");
                const subject = item.subject_key
                  ? { kind: "requirement" as const, key: item.subject_key }
                  : item.navigation
                    ? {
                        kind: "record" as const,
                        record_key: item.navigation.record_key,
                      }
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
          )
        )}
        {alternative && (
          <div className="record-progression__meta">Alternative prerequisite</div>
        )}
      </ProgressionRelationshipIdentity>
    </li>
  );
}
