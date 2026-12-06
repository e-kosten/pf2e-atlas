import { useLocation } from "@tanstack/react-router";
import {
  queryOptions,
  useQuery,
  useQueryClient,
  type QueryClient,
} from "@tanstack/react-query";
import { App } from "antd";
import { ArrowLeft, BookOpen, FileText, Link } from "lucide-react";
import {
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
} from "react";
import { AtlasApiError, getReadiness } from "../../api/atlasApi";
import { AtlasButtonLink, AtlasLink } from "../../app/AtlasLink";
import { canFocusTabElement, useDesktopTab } from "../../app/DesktopTabContext";
import {
  progressionDestination,
  progressionResultsDestination,
  recordDestination,
} from "../../app/destinations";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import type {
  ProgressionLocation,
  ProgressionMode,
  ProgressionResults,
  ProgressionResultsOrigin,
} from "../../app/progressionLocation";
import { useAtlasRouter } from "../../app/router";
import type {
  ProgressionGraphSubject,
  RecordDetailView,
  RecordNavigationView,
} from "../../generated/atlas";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import {
  referenceQueryMeta,
  retireReferenceQueries,
} from "../../shared/queries/referenceQueries";
import {
  progressionVisitKey,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
} from "../../shared/records/progressionVisit";
import { ProgressionModeControl } from "../../shared/records/ProgressionModeControl";
import { ProgressionError } from "../../shared/records/ProgressionError";
import { RecordProgression } from "../../shared/records/RecordProgression";
import {
  ReferenceHelpProvider,
  useReferenceHelpHandler,
  useReferenceRecordNavigation,
} from "../../shared/records/ReferenceHelp";
import { ReferenceHelpHost } from "../../shared/records/ReferenceHelpHost";
import { recordDetailQueryOptions } from "../../shared/records/recordDetailQuery";
import {
  progressionNeedsReload,
  prepareProgressionList,
  progressionQuery,
  requirementOverviewQuery,
  type RequirementOverview,
} from "../../shared/records/recordExploreQueries";
import { PaneIconButton } from "../../shared/ui/actions/PaneAction";
import {
  ProgressionActivation,
  ProgressionPreparationStatus,
  type SubjectActivation,
} from "../../shared/records/ProgressionSubjectLink";
import { DirectoryHeader } from "../../shared/ui/pages/EntityIndexPage";
import { ProgressionFinder, type FinderBookmark } from "./ProgressionFinder";
import { RequirementProgression } from "./RequirementProgression";
import "./progressionPage.css";

function identity(subject: ProgressionGraphSubject) {
  return subject.kind === "record"
    ? `record:${subject.record_key}`
    : `requirement:${subject.key}`;
}

type WorkspaceRoot = {
  subject: ProgressionGraphSubject;
  generation: string;
} & (
  | {
      kind: "record";
      detail: RecordDetailView;
      rules?: { title: string; navigation: RecordNavigationView };
    }
  | { kind: "requirement"; overview: RequirementOverview }
);

function workspaceRoot(
  client: QueryClient,
  generation?: string,
  subject?: ProgressionGraphSubject,
) {
  return queryOptions({
    queryKey: ["progression-workspace", generation, subject],
    meta: referenceQueryMeta,
    enabled: Boolean(generation && subject),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }): Promise<WorkspaceRoot> => {
      if (!subject || !generation) throw new Error("Missing progression subject");
      if (subject.kind === "requirement") {
        const overview = await client.fetchQuery(
          requirementOverviewQuery(subject.key, generation),
        );
        signal.throwIfAborted();
        return { kind: "requirement", overview, subject, generation };
      }
      const [detail] = await Promise.all([
        client.fetchQuery(
          recordDetailQueryOptions(subject.record_key, undefined, generation),
        ),
        client.fetchQuery(
          progressionQuery(subject.record_key, generation, { kind: "overview" }),
        ),
      ]);
      signal.throwIfAborted();
      if (!detail.progression)
        throw new AtlasApiError(404, "This record has no progression to explore.");
      let rules: Extract<WorkspaceRoot, { kind: "record" }>["rules"];
      if (detail.presentation.body.kind === "class") {
        const navigation = detail.presentation.body.value.journal?.navigation;
        if (navigation) rules = { title: "Class rules", navigation };
      } else if (detail.progression.archetype_rules) {
        rules = {
          title: "Archetype rules",
          navigation: detail.progression.archetype_rules,
        };
      }
      return { kind: "record", detail, subject, generation, rules };
    },
  });
}

const defaultResults: ProgressionResults = { text: "", category: "skills" };
const defaultBookmark: FinderBookmark = { scroll: 0 };
type ResultsBookmark = { criteria: ProgressionResults; bookmark: FinderBookmark };

function sameResults(left: ProgressionResults, right: ProgressionResults) {
  return left.text === right.text && left.category === right.category;
}

export function ProgressionPage({ location }: { location: ProgressionLocation }) {
  usePageTitle("Progression");
  const client = useQueryClient();
  const router = useAtlasRouter();
  const tab = useDesktopTab();
  const tabId = tab?.id ?? "browser";
  const route = useLocation();
  const entry = route.state.__TSR_key ?? route.href;
  const visit = route.state.atlasProgressionVisit ?? entry;
  const resultsOrigin = route.state.atlasProgressionResultsOrigin;
  const resultsVisit = route.state.atlasProgressionResultsVisit ?? entry;
  const results = (!location.invalid && location.results) || defaultResults;
  const readiness = useQuery({
    queryKey: ["readiness"],
    queryFn: getReadiness,
    enabled: false,
  });
  const generation = readiness.data?.artifact_generation ?? undefined;
  const subject = location.invalid ? undefined : location.subject;
  const root = useQuery(workspaceRoot(client, generation, subject));
  const active = root.data;
  const currentMode = location.invalid ? undefined : location.mode;
  const finderOpen = !subject || root.isError;
  const surfaceEntry = finderOpen ? resultsVisit : entry;
  const selectedResults = useRef<ProgressionResults>(undefined);
  const bookmarkKey = (visit: string) =>
    progressionVisitKey(
      scopeProgressionVisit(router, visit),
      generation ?? "",
      { kind: "results", tab: tabId },
      "finder",
    );
  const resultsBookmarkKey = bookmarkKey(resultsVisit);
  useLayoutEffect(() => {
    if (!generation || !finderOpen) return;
    return retainProgressionVisit(
      router,
      client,
      scopeProgressionVisit(router, resultsVisit),
      generation,
      { kind: "results", tab: tabId },
    );
  }, [client, finderOpen, generation, resultsVisit, router, tabId]);
  const getBookmark = (criteria: ProgressionResults) => {
    const local = client.getQueryData<ResultsBookmark>(resultsBookmarkKey);
    if (local && sameResults(criteria, local.criteria)) return local.bookmark;
    if (resultsOrigin && sameResults(criteria, resultsOrigin.results)) {
      const origin = client.getQueryData<ResultsBookmark>(
        bookmarkKey(resultsOrigin.visit),
      );
      if (origin && sameResults(criteria, origin.criteria)) return origin.bookmark;
    }
    return defaultBookmark;
  };
  const storeBookmark = (bookmark: FinderBookmark, criteria: ProgressionResults) => {
    if (!generation) return;
    client
      .getQueryCache()
      .build<ResultsBookmark>(client, {
        ...progressionVisitQueryOptions,
        queryKey: resultsBookmarkKey,
      })
      .setData({ criteria, bookmark });
  };
  const replaceResults = useCallback(
    (criteria: ProgressionResults) =>
      router.navigate({
        ...progressionResultsDestination(criteria),
        replace: true,
        resetScroll: false,
        state: (state) => ({ ...state, atlasProgressionResultsVisit: resultsVisit }),
      }),
    [resultsVisit, router],
  );
  const origins = useRef(
    new Map<string, { href: string; occurrence: number; scroll?: number }>(),
  );
  const heading = useRef<HTMLHeadingElement>(null);
  const breadcrumb = useRef<HTMLAnchorElement>(null);
  const breadcrumbOpener = useRef<string>(undefined);
  const content = useRef<HTMLDivElement>(null);
  const finderRegion = useRef<HTMLElement>(null);
  const serial = useRef({ request: 0 });
  const [intentRevision, setIntentRevision] = useState(0);
  const beginIntent = useCallback(() => {
    const next = ++serial.current.request;
    setIntentRevision(next);
    return next;
  }, []);
  const isCurrentIntent = useCallback(
    (revision: number) => serial.current.request === revision,
    [],
  );
  const requestedFocus = useRef<string>(undefined);
  const initialEntry = useRef(entry);
  const focusedEntry = useRef<string>(undefined);
  const lastGraphEntry = useRef<{ href: string; followed: boolean }>(undefined);
  const [pending, setPending] = useState<
    SubjectActivation & { entry: string; failed?: true; refresh?: boolean }
  >();
  const surfaceKey = JSON.stringify([
    surfaceEntry,
    generation,
    tab?.activation,
    tab?.active,
  ]);
  const [trackedSurface, setTrackedSurface] = useState(surfaceKey);
  if (trackedSurface !== surfaceKey) {
    setTrackedSurface(surfaceKey);
    if (pending) setPending(undefined);
  }
  const livePending =
    pending?.entry === surfaceEntry && tab?.active !== false ? pending : undefined;
  const openingSubject = Boolean(livePending && !livePending.failed);
  const commitResults = useCallback(
    (criteria: ProgressionResults) => {
      if (!openingSubject) void replaceResults(criteria);
    },
    [openingSubject, replaceResults],
  );
  useLayoutEffect(() => {
    const guard = serial.current;
    return () => {
      guard.request++;
    };
  }, [surfaceEntry, generation, tab?.activation, tab?.active]);

  useLayoutEffect(() => {
    if (!active) return;
    client.setQueryData(["progression-return", tabId], {
      subject: active.subject,
      mode: currentMode,
      visit,
      resultsOrigin,
    });
  }, [active, client, currentMode, resultsOrigin, tabId, visit]);

  useLayoutEffect(() => {
    if (finderOpen) {
      focusedEntry.current = undefined;
      lastGraphEntry.current = undefined;
      return;
    }
    if (tab?.active === false || !active) return;
    const target = requestedFocus.current;
    const followed = Boolean(route.state.atlasProgressionFollow);
    const lastGraph = lastGraphEntry.current;
    lastGraphEntry.current =
      currentMode === "graph" ? { href: route.href, followed } : undefined;
    if (focusedEntry.current === entry && target !== identity(active.subject)) return;
    focusedEntry.current = entry;
    const origin = origins.current.get(visit);
    if (target === identity(active.subject)) {
      requestedFocus.current = undefined;
      heading.current?.focus({ preventScroll: true });
    } else if (breadcrumbOpener.current === visit) {
      breadcrumbOpener.current = undefined;
      breadcrumb.current?.focus({ preventScroll: true });
    } else if (
      currentMode === "graph" &&
      (followed || (lastGraph?.href === route.href && lastGraph.followed))
    ) {
      // The graph restores its inspector focus on a same-address history step.
      return;
    } else if (origin) {
      const links = [
        ...(content.current?.querySelectorAll<HTMLAnchorElement>("a[href]") ?? []),
      ].filter((item) => item.href === origin.href && canFocusTabElement(item));
      const link = links[origin.occurrence] ?? links[0];
      if (content.current && origin.scroll != null)
        content.current.scrollTop = origin.scroll;
      (link ?? heading.current)?.focus({ preventScroll: true });
    } else if (entry !== initialEntry.current) {
      (breadcrumb.current ?? heading.current)?.focus({ preventScroll: true });
    }
  }, [
    active,
    currentMode,
    entry,
    finderOpen,
    route.href,
    route.state.atlasProgressionFollow,
    tab?.active,
    visit,
  ]);

  const reload = useCallback(async () => {
    const fresh = await readiness.refetch();
    await retireReferenceQueries(client);
    if (fresh.data?.artifact_generation === generation && subject) await root.refetch();
  }, [client, generation, readiness, root, subject]);
  function cancelActivation() {
    selectedResults.current = undefined;
    setPending(undefined);
    return beginIntent();
  }

  const onReference = useReferenceRecordNavigation();
  const onHelp = useReferenceHelpHandler();
  const onReload = () => {
    cancelActivation();
    void reload();
  };
  const onModeChange = (mode: ProgressionMode) => {
    if (!active) return;
    cancelActivation();
    void router.navigate({
      ...progressionDestination(active.subject, mode),
      replace: true,
      resetScroll: false,
      state: (state) => ({ ...state, atlasProgressionVisit: visit }),
    });
  };
  async function prepare(intent: SubjectActivation) {
    if (!generation || tab?.active === false) return;
    const request = beginIntent();
    const activatedResults = selectedResults.current ?? results;
    setPending({ ...intent, entry: surfaceEntry });
    const currentReference = () =>
      request === serial.current.request &&
      client.getQueryData<Awaited<ReturnType<typeof getReadiness>>>(["readiness"])
        ?.artifact_generation === generation;
    const current = () =>
      currentReference() &&
      canFocusTabElement(intent.fromResults ? finderRegion.current : intent.trigger) &&
      (router.state.location.state.__TSR_key ?? router.state.location.href) === entry;
    try {
      const next = await client.fetchQuery(
        workspaceRoot(client, generation, intent.destination),
      );
      const mode = intent.mode;
      let seedGraph: ((client: QueryClient, visit: string) => void) | undefined;
      if (mode === "graph") {
        const host = canFocusTabElement(content.current)
          ? content.current
          : finderRegion.current;
        if (!host || !current()) return;
        const session = import("../../shared/records/ProgressionGraph");
        if (next.kind === "record") {
          const key = next.detail.selected.record_key;
          const [{ prepareProgressionGraph }, overview, incoming] = await Promise.all([
            session,
            client.fetchQuery(progressionQuery(key, generation, { kind: "overview" })),
            client.fetchQuery(
              progressionQuery(key, generation, {
                kind: "graph",
                direction: "incoming",
                offset: 0,
              }),
            ),
          ]);
          if (!current()) return;
          seedGraph = await prepareProgressionGraph(
            {
              kind: "record",
              detail: next.detail,
              overview,
              incoming: incoming.result.page,
              incomingSettled: true,
            },
            host,
          );
        } else {
          const { prepareProgressionGraph } = await session;
          if (!current()) return;
          seedGraph = await prepareProgressionGraph(next, host);
        }
      } else if (next.kind === "record") {
        await prepareProgressionList(
          client,
          next.detail.selected.record_key,
          generation,
        );
      }
      if (!current()) return;
      if (!intent.fromResults && intent.trigger instanceof HTMLAnchorElement) {
        const href = intent.trigger.href;
        const same = [
          ...(content.current?.querySelectorAll<HTMLAnchorElement>("a[href]") ?? []),
        ].filter((link) => link.href === href && canFocusTabElement(link));
        origins.current.set(visit, {
          href,
          occurrence: same.indexOf(intent.trigger),
          scroll: content.current?.scrollTop,
        });
      }
      if (intent.fromResults && (subject || !sameResults(activatedResults, results))) {
        await replaceResults(activatedResults);
        const currentLocation = router.state.location;
        if (
          !currentReference() ||
          currentLocation.state.atlasProgressionResultsVisit !== resultsVisit ||
          currentLocation.href !==
            destinationHref(progressionResultsDestination(activatedResults)) ||
          !canFocusTabElement(finderRegion.current)
        )
          return;
      }
      selectedResults.current = undefined;
      const nextVisit = crypto.randomUUID();
      seedGraph?.(client, scopeProgressionVisit(router, nextVisit));
      requestedFocus.current = identity(next.subject);
      setPending(undefined);
      await router.navigate({
        ...intent.link,
        resetScroll: false,
        state: {
          atlasProgressionVisit: nextVisit,
          atlasProgressionResultsOrigin: intent.fromResults
            ? { visit: resultsVisit, results: activatedResults }
            : resultsOrigin,
        },
      });
    } catch (error) {
      if (current())
        setPending({
          ...intent,
          entry: surfaceEntry,
          failed: true,
          refresh: progressionNeedsReload(error),
        });
    }
  }

  function subjectHeader(viewControl?: ReactNode) {
    if (!active) return null;
    return (
      <ProgressionSubjectHeader
        heading={heading}
        breadcrumb={breadcrumb}
        onBreadcrumb={() => {
          cancelActivation();
          breadcrumbOpener.current = visit;
        }}
        resultsOrigin={resultsOrigin}
        name={
          active.kind === "record"
            ? active.detail.record.title
            : active.overview.node.label
        }
        context={
          active.kind === "requirement"
            ? (active.overview.context ?? undefined)
            : undefined
        }
        navigation={
          active.kind === "record"
            ? active.detail.selected
            : (active.overview.node.navigation ?? undefined)
        }
        subject={active.subject}
        mode={currentMode}
        viewControl={viewControl}
        rules={active.kind === "record" ? active.rules : undefined}
      />
    );
  }

  return (
    <ProgressionActivation
      value={{
        mode: currentMode ?? route.state.atlasProgressionResultsMode,
        pending: livePending,
        activate: (intent) => void prepare(intent),
        cancel: cancelActivation,
        revision: intentRevision,
        isCurrent: isCurrentIntent,
        retry: () => {
          if (livePending?.refresh) {
            setPending(undefined);
            void reload();
          } else if (livePending) void prepare(livePending);
        },
      }}
    >
      <ReferenceHelpProvider
        onReference={
          onReference &&
          ((...args) => {
            cancelActivation();
            onReference(...args);
          })
        }
        onHelp={
          onHelp &&
          ((...args) => {
            cancelActivation();
            onHelp(...args);
          })
        }
      >
        <main className="directory-page progression-page">
          {finderOpen && <DirectoryHeader title="Progression" />}
          {location.invalid && (
            <p role="status">
              This progression link is invalid. Choose a subject below.
            </p>
          )}
          {root.isError && (
            <ProgressionError
              error={root.error}
              retry={() => void root.refetch()}
              onReload={onReload}
              reloadLabel="Refresh reference data"
            />
          )}
          <div className="progression-page__panes">
            {finderOpen && (
              <section
                className="progression-page__finder"
                aria-label="Find a progression subject"
                ref={finderRegion}
              >
                <ProgressionFinder
                  key={JSON.stringify([generation, resultsVisit])}
                  generation={generation}
                  criteria={results}
                  getBookmark={getBookmark}
                  setBookmark={storeBookmark}
                  onCriteria={commitResults}
                  onActivateResult={(bookmark, criteria) => {
                    selectedResults.current = criteria;
                    storeBookmark(bookmark, criteria);
                  }}
                  onEdit={cancelActivation}
                  onReload={onReload}
                  focusSearch={Boolean(route.state.atlasProgressionResultsVisit)}
                  active={tab?.active !== false}
                />
              </section>
            )}
            {subject && !active && !root.isError && (
              <div className="progression-page__main progression-page__detail">
                <ProgressionSubjectHeader
                  heading={heading}
                  breadcrumb={breadcrumb}
                  onBreadcrumb={() => {
                    breadcrumbOpener.current = visit;
                  }}
                  resultsOrigin={resultsOrigin}
                  name="Progression"
                  subject={subject}
                  mode={currentMode}
                  preparing
                  viewControl={
                    <ProgressionModeControl mode={currentMode ?? "list"} disabled />
                  }
                />
              </div>
            )}
            {active && (
              <ReferenceHelpHost generation={active.generation}>
                <div
                  className="progression-page__main progression-page__detail"
                  ref={content}
                  key={visit}
                >
                  {active.kind === "record" ? (
                    <RecordProgressionWorkspace
                      detail={active.detail}
                      visit={visit}
                      mode={currentMode}
                      onModeChange={onModeChange}
                      onReload={onReload}
                      header={subjectHeader}
                    />
                  ) : (
                    <RequirementProgression
                      generation={active.generation}
                      overview={active.overview}
                      visit={visit}
                      mode={currentMode ?? "list"}
                      onModeChange={onModeChange}
                      onReload={onReload}
                      header={subjectHeader}
                    />
                  )}
                </div>
              </ReferenceHelpHost>
            )}
          </div>
        </main>
      </ReferenceHelpProvider>
    </ProgressionActivation>
  );
}

function RecordProgressionWorkspace({
  detail,
  visit,
  mode,
  onModeChange,
  onReload,
  header,
}: {
  detail: RecordDetailView;
  visit: string;
  mode?: ProgressionMode;
  onModeChange: (mode: ProgressionMode) => void;
  onReload: () => void;
  header?: (viewControl: ReactNode) => ReactNode;
}) {
  const onReference = useReferenceRecordNavigation();
  if (!onReference) return null;
  return (
    <RecordProgression
      detail={detail}
      onReference={onReference}
      onReload={onReload}
      reloadLabel="Refresh reference data"
      workspace={{ visit, mode, onModeChange, header }}
    />
  );
}

function ProgressionSubjectHeader({
  heading,
  breadcrumb,
  onBreadcrumb,
  resultsOrigin,
  name,
  context,
  navigation,
  subject,
  mode,
  viewControl,
  preparing,
  rules,
}: {
  heading: React.RefObject<HTMLHeadingElement | null>;
  breadcrumb: React.RefObject<HTMLAnchorElement | null>;
  onBreadcrumb: () => void;
  resultsOrigin?: ProgressionResultsOrigin;
  name: string;
  context?: string;
  navigation?: RecordNavigationView;
  subject: ProgressionGraphSubject;
  mode?: ProgressionMode;
  viewControl?: ReactNode;
  preparing?: boolean;
  rules?: { title: string; navigation: RecordNavigationView };
}) {
  const onReference = useReferenceRecordNavigation();
  const { message } = App.useApp();
  const record =
    navigation &&
    recordDestination({ recordKey: navigation.record_key, selection: navigation });

  function read(
    event: MouseEvent<HTMLElement>,
    destination?: RecordNavigationView | null,
  ) {
    if (!destination || !onReference || !isPrimaryActivation(event)) return;
    event.preventDefault();
    onReference(destination.record_key, event.currentTarget, destination);
  }
  async function copyLink() {
    const href = destinationHref(progressionDestination(subject, mode));
    try {
      await navigator.clipboard.writeText(new URL(href, window.location.origin).href);
      void message.success("Link copied");
    } catch {
      void message.error("Could not copy the progression link.");
    }
  }
  return (
    <header className="progression-page__subject">
      <div>
        <nav aria-label="Breadcrumb" className="progression-page__breadcrumb">
          <AtlasLink
            {...progressionResultsDestination(resultsOrigin?.results)}
            state={{
              atlasProgressionResultsVisit: crypto.randomUUID(),
              atlasProgressionResultsOrigin: resultsOrigin,
              atlasProgressionResultsMode: mode,
            }}
            resetScroll={false}
            ref={breadcrumb}
            activeOptions={{ exact: true }}
            onClick={(event) => {
              if (isPrimaryActivation(event)) onBreadcrumb();
            }}
          >
            <ArrowLeft size={16} aria-hidden="true" />
            {resultsOrigin ? "Back to results" : "Find subject"}
          </AtlasLink>
        </nav>
        <h1 ref={heading} tabIndex={-1}>
          {name}
        </h1>
        {context && <p>{context}</p>}
      </div>
      <div className="action-group progression-page__subject-actions">
        <div className="action-group progression-page__view-actions">
          {viewControl}
          <PaneIconButton
            label={
              "__TAURI__" in window
                ? "Copy local progression URL"
                : "Copy progression link"
            }
            icon={<Link size={16} aria-hidden="true" />}
            disabled={preparing}
            onClick={() => void copyLink()}
          />
        </div>
        {(rules || record) && (
          <div className="action-group">
            {rules && (
              <AtlasButtonLink
                {...recordDestination({
                  recordKey: rules.navigation.record_key,
                  selection: rules.navigation,
                })}
                onClick={(event) => read(event, rules.navigation)}
                type="text"
                icon={<BookOpen size={16} aria-hidden="true" />}
              >
                {rules.title}
              </AtlasButtonLink>
            )}
            {record && (
              <AtlasButtonLink
                {...record}
                onClick={(event) => read(event, navigation)}
                type="text"
                icon={<FileText size={16} aria-hidden="true" />}
              >
                Read record
              </AtlasButtonLink>
            )}
          </div>
        )}
      </div>
      <ProgressionPreparationStatus
        message={preparing ? "Loading progression…" : undefined}
      />
    </header>
  );
}
