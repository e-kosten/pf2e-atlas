import { useRouter, useLocation } from "@tanstack/react-router";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  useCallback,
  useLayoutEffect,
  useRef,
  useState,
  type ComponentProps,
} from "react";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { appError } from "../../shared/feedback/errorMessages";
import { getReadiness } from "../../api/atlasApi";
import { canFocusTabElement, useDesktopTab } from "../../app/DesktopTabContext";
import { contextualGraphVisit } from "../../app/contextualBack";
import { AtlasLink } from "../../app/AtlasLink";
import {
  progressionDestination,
  progressionResultsDestination,
} from "../../app/destinations";
import { destinationHref } from "../../app/navigation";
import {
  progressionLocation,
  type ProgressionResults,
} from "../../app/progressionLocation";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import {
  retireReferenceQueries,
  useRejectedReferenceGeneration,
} from "../../shared/queries/referenceQueries";
import {
  expiredInspection,
  progressionPreferredMode,
  progressionVisitKey,
  progressionVisitQueryOptions,
  retainProgressionVisit,
  scopeProgressionVisit,
} from "../../shared/records/progressionVisit";
import { ProgressionError } from "../../shared/records/ProgressionError";
import { ReferenceHelpHost } from "../../shared/records/ReferenceHelpHost";
import { useRecordPreview } from "../../shared/records/useRecordPreview";
import { AddToRecordButton } from "../record-actions/AddToRecordButton";
import { DirectoryHeader } from "../../shared/ui/pages/EntityIndexPage";
import {
  ProgressionFinder,
  useFinderVisitKey,
  type FinderBookmark,
} from "./ProgressionFinder";
import "./progressionPage.css";

import {
  ProgressionWorkspace,
  useProgressionRoot,
} from "../../shared/records/ProgressionWorkspace";
const defaultResults: ProgressionResults = { text: "", category: "skills" };
const defaultBookmark: FinderBookmark = { scroll: 0 };
type ResultsBookmark = {
  graph: boolean;
  criteria: ProgressionResults;
  bookmark: FinderBookmark;
};

function sameResults(left: ProgressionResults, right: ProgressionResults) {
  return left.text === right.text && left.category === right.category;
}

export function ProgressionPage() {
  usePageTitle("Progression");
  const client = useQueryClient();
  const router = useRouter();
  const tab = useDesktopTab();
  const tabId = tab?.id ?? "browser";
  const route = useLocation();
  const location = progressionLocation(route.search);
  const entry = route.state.__TSR_key ?? route.href;
  // A book opened from a direct graph URL adds a same-address history
  // entry. Keep the graph and its active picker mounted behind that reader.
  const visit =
    route.state.atlasProgressionVisit ?? contextualGraphVisit(router, route) ?? entry;
  const resultsOrigin = route.state.atlasProgressionResultsOrigin;
  const resultsVisit = route.state.atlasProgressionResultsVisit ?? entry;
  const results = (!location.invalid && location.results) || defaultResults;
  const readiness = useQuery({
    queryKey: ["readiness"],
    queryFn: getReadiness,
    enabled: false,
  });
  const generation = readiness.data?.artifact_generation ?? undefined;
  const finderMode = progressionPreferredMode(router);
  const graph = finderMode === "graph";
  const finderKey = useFinderVisitKey(resultsVisit, generation);
  const rejected = useRejectedReferenceGeneration(generation);
  const restore =
    !location.invalid && location.subject && location.mode === "graph"
      ? expiredInspection(client, router, route, generation)
      : undefined;
  useLayoutEffect(() => {
    if (!restore) return;
    void router.navigate({
      ...progressionDestination(restore, "graph"),
      replace: true,
      resetScroll: false,
      state: (state) => ({
        ...state,
        atlasProgressionBookmark: undefined,
        atlasProgressionFollow: undefined,
      }),
    });
  }, [restore, router]);
  const subject = restore ?? (location.invalid ? undefined : location.subject);
  const requestedMode = location.invalid ? undefined : location.mode;
  const { root, active } = useProgressionRoot(
    generation,
    subject,
    requestedMode,
    location.invalid || restore ? undefined : location.focus,
  );
  const currentMode = requestedMode;
  const finderOpen = !subject || root.isError;
  const unavailablePath =
    !location.invalid &&
    (location.focus || subject?.visit_scope) &&
    appError(root.error)?.code === "invalid_request";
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
    const restore = (saved: ResultsBookmark): FinderBookmark =>
      saved.graph === graph || !criteria.text
        ? saved.bookmark
        : { ...saved.bookmark, scroll: 0, changedMode: true };
    const local = client.getQueryData<ResultsBookmark>(resultsBookmarkKey);
    if (local && sameResults(criteria, local.criteria)) return restore(local);
    if (resultsOrigin && sameResults(criteria, resultsOrigin.results)) {
      const origin = client.getQueryData<ResultsBookmark>(
        bookmarkKey(resultsOrigin.visit),
      );
      if (origin && sameResults(criteria, origin.criteria)) return restore(origin);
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
      .setData({ criteria, bookmark, graph });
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

  const finderRegion = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    if (!active) return;
    client.setQueryData(["progression-return", tabId], {
      subject: active.subject,
      focus: active.focus,
      mode: currentMode,
      visit,
      resultsOrigin,
    });
  }, [active, client, currentMode, resultsOrigin, tabId, visit]);

  const [refreshError, setRefreshError] = useState<{
    generation: string;
    error: unknown;
  }>();
  const refreshPending = useRef(false);
  const reload = useCallback(async () => {
    if (refreshPending.current) return;
    refreshPending.current = true;
    setRefreshError(undefined);
    try {
      const fresh = await readiness.refetch({
        cancelRefetch: false,
        throwOnError: true,
      });
      if (rejected && generation) {
        if (
          !fresh.data?.artifact_generation ||
          fresh.data.artifact_generation === generation
        )
          throw new Error("Updated reference data is not available yet.");
        await retireReferenceQueries(client, generation);
      } else {
        await retireReferenceQueries(client);
        if (fresh.data?.artifact_generation === generation && subject)
          await root.refetch();
      }
    } catch (error) {
      if (generation) setRefreshError({ generation, error });
    } finally {
      refreshPending.current = false;
    }
  }, [client, generation, readiness, rejected, root, subject]);

  return (
    <ProgressionWorkspace
      active={active}
      subject={subject}
      mode={currentMode}
      generation={generation}
      visit={visit}
      surfaceEntry={surfaceEntry}
      resultsOrigin={resultsOrigin}
      reload={reload}
      finder={{
        region: finderRegion,
        mode: finderMode,
        open: finderOpen,
        cancel: () => {
          selectedResults.current = undefined;
        },
        prepare: async (currentReference) => {
          const activatedResults = selectedResults.current ?? results;
          if (subject || !sameResults(activatedResults, results)) {
            await replaceResults(activatedResults);
            const currentLocation = router.state.location;
            if (
              !currentReference() ||
              currentLocation.state.atlasProgressionResultsVisit !== resultsVisit ||
              currentLocation.href !==
                destinationHref(
                  progressionResultsDestination(activatedResults),
                  router,
                ) ||
              !canFocusTabElement(finderRegion.current)
            )
              return;
          }

          selectedResults.current = undefined;
          return { visit: resultsVisit, results: activatedResults };
        },
      }}
    >
      {({ detail, openingSubject, cancelActivation, onReload }) => (
        <main className="directory-page progression-page">
          {finderOpen && rejected && <DirectoryHeader title="Progression" />}
          {location.invalid && (
            <p role="status">
              This progression link is invalid. Choose a subject below.
            </p>
          )}
          {rejected && (
            <ProgressionError
              error={
                refreshError?.generation === generation ? refreshError?.error : rejected
              }
              retry={onReload}
              onReload={onReload}
              reloadLabel="Refresh reference data"
            />
          )}
          {!rejected &&
            root.isError &&
            (unavailablePath && subject ? (
              <ErrorNotice
                error={root.error}
                title="This progression path is no longer available"
                description={
                  <AtlasLink
                    {...progressionDestination(
                      { ...subject, visit_scope: undefined },
                      currentMode,
                    )}
                  >
                    Open progression without the selected path
                  </AtlasLink>
                }
              />
            ) : (
              <ProgressionError
                error={root.error}
                retry={() => void root.refetch()}
                onReload={onReload}
                reloadLabel="Refresh reference data"
              />
            ))}
          <div className="progression-page__panes">
            {!rejected && finderOpen && (
              <section
                className="progression-page__finder"
                aria-label="Find a progression subject"
                ref={finderRegion}
              >
                <ProgressionFinderReader
                  key={JSON.stringify([finderKey, graph])}
                  fallbackFocus={() =>
                    finderRegion.current?.querySelector<HTMLInputElement>("input")
                  }
                  generation={generation}
                  criteria={results}
                  getBookmark={getBookmark}
                  setBookmark={storeBookmark}
                  onCriteria={(criteria) => {
                    if (!openingSubject) void replaceResults(criteria);
                  }}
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

            {!rejected && !root.isError && detail}
          </div>
        </main>
      )}
    </ProgressionWorkspace>
  );
}
function ProgressionFinderReader({
  fallbackFocus,
  ...props
}: ComponentProps<typeof ProgressionFinder> & {
  fallbackFocus: () => HTMLElement | null | undefined;
}) {
  const preview = useRecordPreview(undefined, props.generation);
  return (
    <ReferenceHelpHost
      generation={props.generation}
      recordPreview={{ preview, fallbackFocus }}
      recordActions={(record) => (
        <AddToRecordButton recordKey={record.record_key} record={record} />
      )}
    >
      <ProgressionFinder {...props} />
    </ReferenceHelpHost>
  );
}
