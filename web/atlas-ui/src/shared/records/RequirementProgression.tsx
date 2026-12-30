import { SpellPrerequisites } from "./SpellPrerequisites";
import { SpellProgression } from "./SpellProgression";
import { useRouter } from "@tanstack/react-router";
import { isCollection, progressionContextQuery } from "./progressionContextQueries";
import { ProgressionPathSections } from "./progressionContext";
import { ChoiceList } from "./ChoiceProgression";
import {
  ListLinks,
  ProgressionWays,
  opensOptions,
  Qualifications,
  RequirementLink,
} from "./ProgressionListLinks";
import {
  expandedProviderGroups,
  type ProviderDisclosures,
} from "./progressionAccessGroups";
import { useCompleteList } from "./progressionListReads";
import { ProgressionAccessRows, type GroupState } from "./ProgressionAccessRows";
import { recordCaptions, type RecordCaption } from "./progressionRecordIdentity";
import { progressionScroller } from "./progressionScroller";
import {
  ProgressionReadStatus,
  listTarget,
  rememberModeScroll,
  type ListTarget,
  ProgressionListCount,
  ProgressionListLayout,
  type ListPart,
} from "./ProgressionListLayout";
import { useQuery, useInfiniteQuery, useQueryClient } from "@tanstack/react-query";
import {
  useMemo,
  useState,
  lazy,
  Suspense,
  useCallback,
  useLayoutEffect,
  useRef,
} from "react";
import {
  presentation,
  accessSection,
  groupedSections,
  section,
} from "./progressionSections";

import type { ProgressionMode } from "../../app/progressionLocation";
import type {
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
import { flatPrerequisites } from "./progressionRequirements";
import {
  attributeAndSkills,
  requirementPhrase,
} from "./progressionRequirementPresentation";
import { accessLabel } from "./progressionGraphPresentation";
import {
  type ProgressionViewState,
  progressionVisitQueryOptions,
  followProgressionVisit,
  retainProgressionVisit,
  scopeProgressionVisit,
  progressionVisitKey,
} from "./progressionVisit";
import { useRecordReadingVisit } from "./recordExploreLocation";

import {
  choiceOverviewQuery,
  requirementListConnectionsQuery,
  type ChoiceOverview,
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
  visitScope,
  fillPane,
  reloadLabel,
  overview,
  visit,
  transition,
  onReload,
  renderLayout,
}: {
  generation: string;
  visitScope?: string;
  fillPane: boolean;
  reloadLabel: string;
  overview: RequirementOverview | ChoiceOverview;
  visit: string;
  transition: WorkspaceProgressionMode;
  onReload: () => void;
  renderLayout: WorkspaceProgressionLayout;
}) {
  const router = useRouter();
  const client = useQueryClient();
  const readingVisit = useRecordReadingVisit();
  const graphVisit = scopeProgressionVisit(router, visit);
  const subject = overview.node.subject;
  const visitSubject = useMemo(
    () => (visitScope ? { ...subject, visit_scope: visitScope } : subject),
    [subject, visitScope],
  );
  useLayoutEffect(
    () => retainProgressionVisit(router, client, graphVisit, generation, visitSubject),
    [router, client, graphVisit, generation, visitSubject],
  );
  const surface = useRef<HTMLDivElement>(null);
  const getScroller = useCallback(() => progressionScroller(surface.current), []);
  const { mode, pending, error, onGraphPrepared } = transition;
  const staging = mode === "list" && Boolean(onGraphPrepared);
  // Both modes consume the same bound overview and continuation offsets.
  useLayoutEffect(() => {
    const scroll = getScroller();
    if (!scroll) return;
    const key = progressionVisitKey(graphVisit, generation, visitSubject, "view");
    const offset = client.getQueryData<ProgressionViewState>(key)?.scroll[mode];
    if (offset !== undefined) scroll.scrollTop = offset;
    const save = () =>
      client.setQueryData<ProgressionViewState>(key, (prior) => ({
        ...prior,
        scroll: { ...prior?.scroll, [mode]: scroll.scrollTop },
      }));
    scroll.addEventListener("scroll", save, { passive: true });
    return () => scroll.removeEventListener("scroll", save);
  }, [client, getScroller, mode, graphVisit, generation, visitSubject]);
  const [target, setTarget] = useState<ListTarget>();
  // Only the graph staged for this switch should consume the List jump.
  if (mode === "graph" && target) setTarget(undefined);

  function changeView(next: ProgressionMode, recoveryTrigger?: HTMLElement) {
    const saved = client.getQueryData<{ frame?: unknown }>(
      progressionVisitKey(graphVisit, generation, visitSubject, "graph"),
    );
    const destination =
      next === "graph" && mode === "list"
        ? listTarget(surface.current, getScroller(), !!saved?.frame)
        : undefined;
    setTarget(destination);
    transition.request(
      next,
      () => {
        const scrollTop = getScroller()?.scrollTop;
        client.setQueryData<ProgressionViewState>(
          progressionVisitKey(graphVisit, generation, visitSubject, "view"),
          (previous) => ({
            ...previous,
            scroll: rememberModeScroll(previous?.scroll, mode, scrollTop, destination),
          }),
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
          queryKey={["progression-subject-list", generation, visitSubject]}
        >
          {overview.kind === "choice_overview" ? (
            (visitSubject.kind === "choice" || visitSubject.kind === "pool") && (
              <ChoiceList
                target={visitSubject}
                overview={overview}
                visit={visit}
                generation={generation}
                onReload={onReload}
                reloadLabel={reloadLabel}
              />
            )
          ) : (
            <RequirementListVisit
              visit={visit}
              graphVisit={graphVisit}
              visitSubject={visitSubject}
              cancel={transition.cancel}
              overview={overview}
              visitScope={visitScope}
              generation={generation}
              onReload={onReload}
            />
          )}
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
            subject={visitSubject}
            visit={graphVisit}
            onFollow={(graph) =>
              transition.follow
                ? transition.follow({ graph })
                : followProgressionVisit(
                    router,
                    client,
                    {
                      readingVisit,
                      workspaceVisit: visit,
                      generation,
                      subject: visitSubject,
                    },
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

function RequirementListVisit({
  graphVisit,
  visitSubject,
  cancel,
  ...props
}: Omit<RequirementListProps, "expansion"> & {
  graphVisit: string;
  visitSubject: Parameters<typeof progressionVisitKey>[2];
  cancel: () => void;
}) {
  const { generation } = props;
  const client = useQueryClient();
  const expandedKey = progressionVisitKey(
    graphVisit,
    generation,
    visitSubject,
    "expanded",
  );
  const { data: disclosures } = useQuery({
    ...progressionVisitQueryOptions,
    queryKey: expandedKey,
    initialData: { overrides: {} } as ProviderDisclosures,
    enabled: false,
  });
  const expansion = {
    disclosures,
    setExpanded: (key: string, open: boolean) => {
      cancel();
      client.setQueryData<ProviderDisclosures>(expandedKey, (prior) => ({
        ...prior,
        overrides: { ...prior?.overrides, [key]: open },
      }));
    },
  };
  return <RequirementList {...props} expansion={expansion} />;
}

type RequirementListProps = {
  visit: string;
  visitScope?: string;
  expansion: Pick<GroupState, "setExpanded"> & { disclosures: ProviderDisclosures };
  overview: RequirementOverview;
  generation: string;
  onReload: () => void;
};

function RequirementList(props: RequirementListProps) {
  const subject = props.overview.node.subject;
  const target = { ...subject, visit_scope: props.visitScope };
  const path = useQuery(progressionContextQuery(target, props.generation));
  const selfPool = isCollection(target, path.data);
  const pool = useQuery({
    ...choiceOverviewQuery(
      subject.kind === "requirement" ? subject.key : "",
      props.generation,
      props.visitScope,
      "requirement",
    ),
    enabled: selfPool,
  });

  const incoming = useRequirementParts("incoming", props, selfPool);
  const outgoing = useRequirementParts("outgoing", props, selfPool);
  if (selfPool && pool.data?.active?.choice.step?.spell) {
    const { provider, choice } = pool.data.active;
    return (
      <div className="record-progression">
        <ProgressionSubjectLink
          subject={provider.subject}
          visitScope={provider.visit_scope}
          label={provider.label}
        >
          All of {provider.label}
        </ProgressionSubjectLink>
        <SpellProgression links={[choice]} generation={props.generation} />
      </div>
    );
  }
  if (selfPool && pool.data) return <div role="alert">Spell choice unavailable.</div>;
  const tradition =
    !selfPool &&
    !props.visitScope &&
    !!props.overview.node.spell_search &&
    subject.kind === "requirement";
  return (
    <div
      className="record-progression record-progression__compact-rows"
      data-spell-tradition={tradition || undefined}
    >
      <ProgressionPathSections
        generation={props.generation}
        target={target}
        parts={[...incoming, ...outgoing]}
        context={path.data}
      >
        <Qualifications notes={props.overview.node.qualifications} />
        <ListLinks links={props.overview.node.facts} />
        <ListLinks links={props.overview.node.related} />
      </ProgressionPathSections>
      {tradition && path.isSuccess && (
        <SpellPrerequisites
          key={JSON.stringify([props.generation, subject])}
          scope={{ key: subject.key, artifact_generation: props.generation }}
          label={props.overview.node.label}
        />
      )}
      {selfPool &&
        (pool.error ? (
          <ProgressionError
            error={pool.error}
            retry={() => void pool.refetch()}
            onReload={props.onReload}
          />
        ) : (
          <LoadingStatus label="Loading options…" />
        ))}
    </div>
  );
}

function useRequirementParts(
  direction: ProgressionPathDirection,
  { expansion, overview, generation, onReload, visitScope }: RequirementListProps,
  selfPool: boolean,
): ListPart[] {
  const first = overview[direction];
  const client = useQueryClient();
  const subject = overview.node.subject;
  const key = subject.kind === "record" ? "" : subject.key;
  const queryKey = ["progression-subject-list", generation, key, visitScope, direction];
  const query = useInfiniteQuery({
    queryKey,
    meta: boundReferenceMeta(generation),
    initialPageParam: 0,
    initialData: { pages: [first], pageParams: [0] },
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ pageParam }) =>
      pageParam === 0
        ? first
        : client.fetchQuery(
            requirementListConnectionsQuery(
              key,
              generation,
              direction,
              pageParam,
              visitScope,
            ),
          ),
    getNextPageParam: (page) => page.next_offset ?? undefined,
  });
  useCompleteList(queryKey, query);
  const pages = isArtifactGenerationChanged(query.error) ? [] : query.data.pages;
  const links = pages.flatMap((page) => page.links);
  const facts = pages.flatMap((page) => page.facts ?? []);
  const expanded =
    direction === "incoming"
      ? expandedProviderGroups(links, expansion.disclosures)
      : [];
  const dependents = pages.flatMap((page) => page.dependents);
  const groups = groupedSections(links, ({ route }) => {
    const base = accessSection(route, direction === "incoming");
    const display = route.kind === "effect" && route.outcome.presentation.spell_index;
    return display && direction === "incoming"
      ? { ...base, key: "spell-index-" + display.section, title: display.title }
      : base;
  }).map((group) => ({ ...group, rows: providerRows(group.rows) }));
  const order = [
    "advancement",
    "learning",
    "preparation",
    "sources",
    "focus",
    "innate",
    "other",
  ].map((k) => "spell-index-" + k);
  groups.sort((a, b) => order.indexOf(a.key) - order.indexOf(b.key));
  const settledEmpty =
    !pages.some((page) => page.links.length) &&
    !dependents.length &&
    !facts.length &&
    !query.hasNextPage &&
    !query.error;
  if (settledEmpty && selfPool) return [];
  if (
    settledEmpty &&
    direction === "incoming" &&
    (overview.attribute ||
      overview.outgoing.facts?.length ||
      overview.node.facts?.length ||
      overview.node.qualifications?.length ||
      overview.outgoing.links.length ||
      overview.outgoing.dependents.length)
  )
    return [];
  if (
    settledEmpty &&
    direction === "outgoing" &&
    (overview.incoming.links.length ||
      overview.incoming.dependents.length ||
      overview.incoming.facts?.length ||
      overview.node.facts?.length ||
      overview.node.qualifications?.length)
  )
    return [];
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
  const parts: ListPart[] = groups.map((group) => ({
    ...group,
    stream: pagesKey,
    body: (
      <>
        {direction === "incoming" &&
          group.kind !== "previous_rank" &&
          group.kind !== "referenced_record" && (
            <ProgressionListCount
              section={group.key}
              count={group.rows.length}
              partial={partial}
            />
          )}
        {group.outcome === "spellcasting_changes" ? (
          <SpellComparison rows={group.rows} partial={partial} />
        ) : (
          <ProgressionAccessRows
            className="record-progression__relations"
            items={group.rows}
            state={
              direction === "incoming"
                ? {
                    expanded,
                    setExpanded: expansion.setExpanded,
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
                routes={group.kind === "referenced_record" ? [] : routes}
              />
            )}
          />
        )}
      </>
    ),
  }));
  if (facts.length) {
    const kind = direction === "incoming" ? "providers" : "facts";
    const links = <ListLinks links={facts} section={kind} partial={partial} />;
    const existing = parts.find((part) => part.kind === kind);
    if (existing)
      existing.body = (
        <>
          {existing.body}
          {links}
        </>
      );
    else parts.push({ ...section(kind), stream: pagesKey, body: links });
  }
  if (dependents.length)
    parts.push({
      ...section(
        "required_by",
        overview.attribute && !partial
          ? dependents.length + (dependents.length === 1 ? " record" : " records")
          : undefined,
      ),
      stream: pagesKey,
      body: (
        <>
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
        </>
      ),
    });
  if (!parts.length)
    parts.push({
      ...section(direction === "incoming" ? "providers" : "required_by"),
      navigable: false,
      stream: pagesKey,
      body: settledEmpty ? (
        <p>
          {overview.attribute
            ? "No records require " + overview.node.label + "."
            : "No known connections."}
        </p>
      ) : null,
    });
  const last = parts[parts.length - 1];
  last.body = (
    <>
      {last.body}
      <ProgressionReadStatus
        error={query.error}
        errorTitle="Progression connections could not load"
        retry={() => void query.fetchNextPage()}
        onReload={onReload}
        reloadLabel="Refresh reference data"
        pending={query.hasNextPage}
      />
    </>
  );
  return parts;
}

function providerRows(links: readonly ProgressionGraphLinkView[]) {
  type Row = { neighbor: ProgressionSubjectView; routes: ProgressionPathAccessView[] };
  const rows: Row[] = [];
  const providers = new Map<string, Row>();
  for (const { neighbor, route } of links) {
    const key =
      route.kind === "effect" &&
      (route.outcome.effect.kind === "proficiency" ||
        (route.outcome.effect.kind === "advancement" &&
          route.outcome.effect.value.kind === "spell")) &&
      neighbor.subject.kind === "record"
        ? JSON.stringify([
            neighbor.subject.record_key,
            neighbor.visit_scope,
            neighbor.qualifications,
            neighbor.facts,
          ])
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
            visitScope={node.visit_scope}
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
        <Qualifications notes={node.qualifications} />
        <ListLinks links={node.facts} />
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
  const action = entry.actions?.length === 1 ? entry.actions[0] : undefined;
  const grouped = !!entry.actions && entry.actions.length > 1;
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
          grouped ? (
            entry.title
          ) : (
            <ProgressionSubjectLink
              subject={
                action?.subject ?? {
                  kind: "record",
                  record_key: entry.navigation.record_key,
                }
              }
              label={entry.title}
              openOptions={action && opensOptions(action)}
              visitScope={action ? action.visit_scope : entry.visit_scope}
              accessibleLabel={
                caption?.disambiguates ? entry.title + " · " + caption.text : undefined
              }
            >
              {entry.title}
            </ProgressionSubjectLink>
          )
        }
        actions={
          <ReadRecord
            navigation={entry.navigation}
            label={`Read ${entry.title}${caption?.disambiguates ? " · " + caption.text : ""}`}
          />
        }
        level={entry.level}
        optionCount={
          grouped ? undefined : action ? action.option_count : entry.option_count
        }
        facts={caption ? [caption.text] : undefined}
      >
        <Qualifications notes={action?.qualifications ?? entry.qualifications} />
        <ProgressionWays actions={entry.actions} title={entry.title} />
        <ListLinks links={entry.facts} />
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
              {requirementPhrase(conditions, (item) => (
                <RequirementLink item={item} />
              ))}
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

// The service supplies a qualified pattern for each rule. Compare complete
// provider bundles here. Every source retains its own destination.
function summaryLines(routes: ProgressionPathAccessView[], partial: boolean) {
  const lines = [];
  for (let i = 0; i < routes.length; i++) {
    const route = routes[i];
    const index =
      route.kind === "effect" ? route.outcome.presentation.spell_index : undefined;
    const first = index?.series;
    if (first && !partial) {
      let end = first;
      while (i + 1 < routes.length) {
        const next = routes[i + 1];
        const series =
          next.kind === "effect"
            ? next.outcome.presentation.spell_index?.series
            : undefined;
        if (
          !series ||
          series.key !== first.key ||
          series.level !== end.level + 1 ||
          series.maximum < end.maximum ||
          series.maximum > end.maximum + 1
        )
          break;
        end = series;
        i++;
      }
      if (end !== first) {
        lines.push({
          id: route.id,
          text: "Levels " + first.level + "–" + end.level + " · " + first.cadence,
        });
        continue;
      }
    }
    const level =
      "level" in route && route.level != null ? "Level " + route.level + " · " : "";
    lines.push({
      id: route.id,
      text: level + (index?.summary || route.notes?.join(" ") || route.label),
    });
  }
  return lines;
}

function SpellComparison({
  rows,
  partial,
}: {
  rows: ReturnType<typeof providerRows>;
  partial: boolean;
}) {
  const sets = new Map<string, typeof rows>();
  for (const row of rows) {
    const ids = row.routes.map((route) =>
      route.kind === "effect" ? route.outcome.spell_pattern : undefined,
    );
    // Incoming outcome pages contain each provider's complete bundle.
    // Keep its links mounted while later providers join the same group.
    const key = ids.every(Boolean)
      ? JSON.stringify([
          ids,
          row.neighbor.qualifications,
          row.neighbor.level,
          row.neighbor.facts,
        ])
      : row.routes[0].id;
    const group = sets.get(key) ?? [];
    group.push(row);
    sets.set(key, group);
  }
  return (
    <div className="spell-comparison">
      {Array.from(sets.values(), (group) => {
        const { routes } = group[0];
        return (
          <section
            key={routes[0].id}
            className={group.length > 1 ? "spell-index-group" : undefined}
          >
            <div className="spell-provider-links">
              {group.map(({ neighbor }) => (
                <ProgressionSubjectLink
                  key={JSON.stringify([neighbor.subject, neighbor.visit_scope])}
                  subject={neighbor.subject}
                  visitScope={neighbor.visit_scope}
                  label={neighbor.label}
                >
                  {neighbor.label}
                </ProgressionSubjectLink>
              ))}
            </div>
            <Qualifications notes={group[0].neighbor.qualifications} />
            <ul>
              {summaryLines(routes, partial).map(({ id, text }) => (
                <li key={id}>{text}</li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}
