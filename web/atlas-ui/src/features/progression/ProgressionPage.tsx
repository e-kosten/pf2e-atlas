import { useLocation } from "@tanstack/react-router";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { App, Button } from "antd";
import { BookOpen, Link, Search } from "lucide-react";
import { useCallback, useRef, useState, type MouseEvent } from "react";
import { AtlasApiError, getReadiness } from "../../api/atlasApi";
import { AtlasLink } from "../../app/AtlasLink";
import { progressionDestination, recordDestination } from "../../app/destinations";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import type {
  ProgressionLocation,
  ProgressionMode,
} from "../../app/progressionLocation";
import { useAtlasRouter } from "../../app/router";
import type {
  ProgressionGraphSubject,
  RecordDetailView,
  RecordNavigationView,
} from "../../generated/atlas";
import { usePageTitle } from "../../shared/browser/usePageTitle";
import {
  isArtifactGenerationChanged,
  referenceQueryMeta,
  retireReferenceQueries,
} from "../../shared/queries/referenceQueries";
import { ProgressionError } from "../../shared/records/ProgressionError";
import { RecordProgression } from "../../shared/records/RecordProgression";
import { useReferenceRecordNavigation } from "../../shared/records/ReferenceHelp";
import { ReferenceHelpHost } from "../../shared/records/ReferenceHelpHost";
import { recordDetailQueryOptions } from "../../shared/records/recordDetailQuery";
import {
  progressionQuery,
  requirementOverviewQuery,
  type RequirementOverview,
} from "../../shared/records/recordExploreQueries";
import { PaneIconButton } from "../../shared/ui/actions/PaneAction";
import { LoadingStatus } from "../../shared/ui/LoadingStatus";
import { PrimaryToolbar } from "../../shared/ui/PrimaryToolbar";
import { AtlasModal } from "../../shared/ui/overlays/AtlasModal";
import { DirectoryHeader } from "../../shared/ui/pages/EntityIndexPage";
import {
  ProgressionFinder,
  type FinderBookmark,
  type FinderDraft,
} from "./ProgressionFinder";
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
  visit: string;
} & (
  | { kind: "record"; detail: RecordDetailView }
  | { kind: "requirement"; overview: RequirementOverview }
);

export function ProgressionPage({ location }: { location: ProgressionLocation }) {
  usePageTitle("Progression");
  const client = useQueryClient();
  const router = useAtlasRouter();
  const entry = useLocation({
    select: (location) =>
      location.state.atlasProgressionVisit ?? location.state.__TSR_key ?? location.href,
  });
  const readiness = useQuery({
    queryKey: ["readiness"],
    queryFn: getReadiness,
    enabled: false,
  });
  const generation = readiness.data?.artifact_generation ?? undefined;
  const [finderOpen, setFinderOpen] = useState(false);
  const [draft, setDraft] = useState<FinderDraft>({ text: "" });
  const [settled, setSettled] = useState<{
    root: WorkspaceRoot;
    mode?: ProgressionMode;
  }>();
  const bookmarkRef = useRef<FinderBookmark>({ scroll: 0 });
  const finderScrollRef = useRef<HTMLDivElement>(null);
  const subject = location.invalid ? undefined : location.subject;
  const root = useQuery<WorkspaceRoot>({
    queryKey: ["progression-workspace", generation, subject, entry],
    meta: referenceQueryMeta,
    enabled: Boolean(generation && subject),
    retry: false,
    staleTime: Infinity,
    queryFn: async ({ signal }) => {
      const selected = subject!;
      const expected = generation!;
      if (selected.kind === "requirement") {
        const overview = await client.fetchQuery(
          requirementOverviewQuery(selected.key, expected),
        );
        signal.throwIfAborted();
        return {
          kind: "requirement",
          overview,
          subject: selected,
          generation: expected,
          visit: entry,
        } as const;
      }
      const [detail] = await Promise.all([
        client.fetchQuery(
          recordDetailQueryOptions(selected.record_key, undefined, expected),
        ),
        client.fetchQuery(
          progressionQuery(selected.record_key, expected, { kind: "overview" }),
        ),
      ]);
      signal.throwIfAborted();
      if (!detail.progression)
        throw new AtlasApiError(404, "This record has no progression to explore.");
      return {
        kind: "record",
        detail,
        subject: selected,
        generation: expected,
        visit: entry,
      } as const;
    },
  });
  const requestedMode = location.invalid ? undefined : location.mode;
  const incoming =
    root.data && subject ? { root: root.data, mode: requestedMode } : undefined;
  const retain = Boolean(
    subject &&
    settled?.root.generation === generation &&
    !isArtifactGenerationChanged(root.error),
  );
  if (incoming && (incoming.root !== settled?.root || incoming.mode !== settled.mode))
    setSettled(incoming);
  else if (!incoming && !retain && settled) setSettled(undefined);
  const displayed = incoming ?? (retain ? settled : undefined);
  const active = displayed?.root;
  const currentMode = displayed?.mode;
  const reload = useCallback(async () => {
    const fresh = await readiness.refetch();
    await retireReferenceQueries(client);
    if (fresh.data?.artifact_generation === generation) await root.refetch();
  }, [client, generation, readiness, root]);
  const onReload = () => void reload();
  const onModeChange = useCallback(
    (mode: ProgressionMode) => {
      if (!active) return;
      void router.navigate({
        ...progressionDestination(active.subject, mode),
        replace: true,
        resetScroll: false,
        state: (state) => ({ ...state, atlasProgressionVisit: active.visit }),
      });
    },
    [active, router],
  );
  const finder = (inDialog: boolean) => (
    <ProgressionFinder
      generation={generation}
      draft={draft}
      bookmarkRef={bookmarkRef}
      pageScrollRef={inDialog ? undefined : finderScrollRef}
      onDraft={setDraft}
      onChoose={() => setFinderOpen(false)}
      onReload={onReload}
      focusSearch={inDialog}
      active={!inDialog || finderOpen}
    />
  );

  return (
    <main className="directory-page progression-page">
      <DirectoryHeader
        title="Progression"
        actions={
          active && (
            <PrimaryToolbar>
              <Button
                icon={<Search size={16} aria-hidden="true" />}
                onClick={() => setFinderOpen(true)}
              >
                Change subject
              </Button>
            </PrimaryToolbar>
          )
        }
      />
      {location.invalid && (
        <p role="status">This progression link is invalid. Choose a subject below.</p>
      )}
      {!active && (!subject || root.isError || location.invalid) && (
        <div
          className="progression-page__main"
          ref={finderScrollRef}
          onScroll={(event) => {
            bookmarkRef.current.scroll = event.currentTarget.scrollTop;
          }}
        >
          {finder(false)}
        </div>
      )}
      {(root.isError || root.isRefetchError) && (
        <ProgressionError
          error={root.error}
          retry={() => void root.refetch()}
          onReload={onReload}
          reloadLabel="Refresh reference data"
        />
      )}
      {subject && root.isFetching && (
        <LoadingStatus
          className={active ? "progression-page__pending" : undefined}
          label="Loading progression…"
        />
      )}
      {active && (
        <ReferenceHelpHost generation={active.generation}>
          <div
            className="progression-page__main"
            key={JSON.stringify([
              active.generation,
              identity(active.subject),
              active.visit,
            ])}
          >
            <ProgressionSubjectHeader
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
            />
            {active.kind === "record" ? (
              <RecordProgressionWorkspace
                detail={active.detail}
                visit={active.visit}
                mode={currentMode}
                onModeChange={onModeChange}
                onReload={onReload}
              />
            ) : (
              <RequirementProgression
                generation={active.generation}
                overview={active.overview}
                visit={active.visit}
                mode={currentMode ?? "list"}
                onModeChange={onModeChange}
                onReload={onReload}
              />
            )}
          </div>
        </ReferenceHelpHost>
      )}
      {active && (
        <AtlasModal
          open={finderOpen}
          onCancel={() => setFinderOpen(false)}
          footer={null}
          title="Change subject"
          width={640}
        >
          {finder(true)}
        </AtlasModal>
      )}
    </main>
  );
}

function RecordProgressionWorkspace({
  detail,
  visit,
  mode,
  onModeChange,
  onReload,
}: {
  detail: RecordDetailView;
  visit: string;
  mode?: ProgressionMode;
  onModeChange: (mode: ProgressionMode) => void;
  onReload: () => void;
}) {
  const onReference = useReferenceRecordNavigation();
  if (!onReference) return null;
  return (
    <RecordProgression
      detail={detail}
      onReference={onReference}
      onReload={onReload}
      reloadLabel="Refresh reference data"
      workspace={{ visit, mode, onModeChange }}
    />
  );
}

function ProgressionSubjectHeader({
  name,
  context,
  navigation,
  subject,
  mode,
}: {
  name: string;
  context?: string;
  navigation?: RecordNavigationView;
  subject: ProgressionGraphSubject;
  mode?: ProgressionMode;
}) {
  const onReference = useReferenceRecordNavigation();
  const { message } = App.useApp();
  const record =
    navigation &&
    recordDestination({ recordKey: navigation.record_key, selection: navigation });
  function read(event: MouseEvent<HTMLElement>) {
    if (!navigation || !onReference || !isPrimaryActivation(event)) return;
    event.preventDefault();
    onReference(navigation.record_key, event.currentTarget, navigation);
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
        <h2>{name}</h2>
        {context && <p>{context}</p>}
      </div>
      <div className="action-group">
        {record && (
          <AtlasLink {...record} onClick={read} className="progression-page__read">
            <BookOpen size={16} aria-hidden="true" /> Read record
          </AtlasLink>
        )}
        <PaneIconButton
          label={
            "__TAURI__" in window
              ? "Copy local progression URL"
              : "Copy progression link"
          }
          icon={<Link size={16} aria-hidden="true" />}
          onClick={() => void copyLink()}
        />
      </div>
    </header>
  );
}
