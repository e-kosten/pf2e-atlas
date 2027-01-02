import { SpellVisit } from "./spellInspection";
import { SpellSources } from "./SpellProgression";
import { useRecordProgressionView } from "./useRecordProgressionView";
import { progressionContextQuery } from "./progressionContextQueries";
import { ProgressionPathSections } from "./progressionContext";
import { ListLink, ListLinks, Qualifications } from "./ProgressionListLinks";
import { useFirstListPage } from "./progressionListReads";
import { progressionScroller } from "./progressionScroller";
import {
  ProgressionListCount,
  type ListPart,
  ProgressionListLayout,
} from "./ProgressionListLayout";
import { optionInstructions, section as describeSection } from "./progressionSections";
import { lazy, Suspense, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { ReadRecord } from "./ProgressionRelationship";
import type { RecordNavigationView } from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  useRejectedReferenceGeneration,
} from "../queries/referenceQueries";
import { LoadingStatus } from "../ui/LoadingStatus";
import type { RecordReferenceHandler } from "./PreparedContent";
import { ProgressionError } from "./ProgressionError";
import {
  ProgressionModeControl,
  type WorkspaceProgressionLayout,
  type WorkspaceProgressionMode,
} from "./ProgressionModeControl";
import { selectorSummary } from "./progressionAccessPresentation";
import {
  type ContributionFocus,
  progressionVisitKey,
  recordVisitSubject,
} from "./progressionVisit";
import {
  type ProgressionRecordRoot,
  type ProgressionContributionRead,
  progressionOverviewQuery,
  progressionListSelection,
  type RecordListSection,
} from "./recordExploreQueries";
import {
  NO_SHOWN_PREREQUISITES,
  type ProgressionContext,
  RequirementList,
  ProgressionResults,
  withPrerequisites,
} from "./ProgressionListReference";
import {
  useRecordConnections,
  ClassProgression,
  HeritageProgression,
} from "./ProgressionListSections";
import { AccessResults, DirectOptions } from "./ProgressionAccessResults";

const ProgressionGraph = lazy(() => import("./ProgressionGraph"));

export function RecordProgression(
  props: Parameters<typeof RecordProgressionContent>[0],
) {
  const rejected = useRejectedReferenceGeneration(props.detail.artifact_generation);
  return rejected ? (
    <ProgressionError
      error={rejected}
      onReload={props.onReload}
      reloadLabel={props.reloadLabel}
    />
  ) : (
    <RecordProgressionContent {...props} />
  );
}

function RecordProgressionContent({
  detail,
  initialFocus,
  initialContribution,
  onReference,
  onReload,
  reloadLabel,
  workspace,
}: {
  detail: ProgressionRecordRoot;
  initialFocus?: ContributionFocus;
  initialContribution?: ProgressionContributionRead;
  workspace: {
    visit: string;
    transition: WorkspaceProgressionMode;
    fillPane: boolean;
    renderLayout: WorkspaceProgressionLayout;
  };
  onReference: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const generation = detail.artifact_generation;
  const transition = workspace.transition;
  const mode = transition.mode;
  const preparingGraph = mode === "list" && transition.pending === "graph";
  const stagingGraph = mode === "list" && Boolean(transition.onGraphPrepared);
  const {
    changeMode,
    surface,
    initialPage,
    branches,
    listJump,
    graphKey,
    visit,
    cancelReaderRestore,
    followGraph,
  } = useRecordProgressionView({
    detail,
    initialFocus,
    initialContribution,
    workspace,
  });
  if (!detail.progression) {
    return <p>No linked progression is available for this record.</p>;
  }
  const viewControl = (
    <ProgressionModeControl
      mode={mode}
      pending={transition.pending}
      onChange={changeMode}
      onCancel={transition.cancel}
    />
  );
  const body = (
    <SpellVisit.Provider
      value={progressionVisitKey(
        visit,
        detail.artifact_generation,
        recordVisitSubject(detail),
        "spell-inspection",
      )}
    >
      <div className="record-progression__view" data-mode={mode} ref={surface}>
        {transition.error != null && (
          <ProgressionError
            error={transition.error}
            retry={transition.retry}
            onReload={onReload}
            reloadLabel={reloadLabel}
          />
        )}
        {mode === "list" && (
          <ProgressionListLayout
            queryKey={["progression", generation, detail.selected.record_key]}
            initialQuery={
              progressionOverviewQuery(
                detail.selected.record_key,
                generation,
                detail.visitScope,
              ).queryKey
            }
          >
            <ProgressionList
              initialPage={initialPage}
              selection={detail.selected}
              generation={generation}
              path={[]}
              visitScope={detail.visitScope}
              shownPrerequisiteKeys={NO_SHOWN_PREREQUISITES}
              {...branches}
              onReference={onReference}
              onReload={onReload}
              reloadLabel={reloadLabel}
            />
          </ProgressionListLayout>
        )}
        {(mode === "graph" || stagingGraph) && (
          <Suspense
            fallback={
              preparingGraph ? null : (
                <LoadingStatus label="Loading progression graph…" />
              )
            }
          >
            <ProgressionGraph
              listTarget={listJump}
              initialPage={initialPage}
              key={graphKey}
              detail={detail}
              workspace={workspace.fillPane}
              visit={visit}
              surface={surface}
              getScroller={() => progressionScroller(surface.current)}
              onReaderJump={cancelReaderRestore}
              onReference={onReference}
              onReload={onReload}
              reloadLabel={reloadLabel}
              onList={(event) => changeMode("list", event.currentTarget)}
              onFollow={followGraph}
              onPrepared={transition.onGraphPrepared}
            />
          </Suspense>
        )}
      </div>
    </SpellVisit.Provider>
  );
  return workspace.renderLayout(viewControl, body);
}

function ProgressionList({
  selection,
  ...context
}: ProgressionContext & {
  selection: RecordNavigationView;
}) {
  const overviewQuery = progressionOverviewQuery(
    selection.record_key,
    context.generation,
    context.visitScope,
  );
  const target = {
    kind: "record",
    record_key: selection.record_key,
    visit_scope: context.visitScope,
  } as const;
  const path = useQuery(progressionContextQuery(target, context.generation));
  const overview = useQuery(overviewQuery);
  const layout = progressionListSelection(overview.data?.result);
  const root = {
    ...context,
    parent: overview.data && {
      ...overview.data.record,
      label: overview.data.record.title,
    },
  };
  const connections = useRecordConnections(
    layout.connections,
    selection,
    root,
    overview.data?.result.family?.kind === "class",
    optionInstructions(
      overview.data?.result.choices,
      overview.data?.result.direct_options?.instructions,
    ),
    overview.data?.result.choices?.filter((link) => link.step?.spell),
  );
  const unavailable = !overview.data || isArtifactGenerationChanged(overview.error);
  useFirstListPage(unavailable && !overview.error);
  const data = overview.data;
  if (unavailable || !data) {
    return overview.error ? (
      <ProgressionError
        error={overview.error}
        retry={() => void overview.refetch()}
        onReload={context.onReload}
        reloadLabel={context.reloadLabel}
      />
    ) : (
      <LoadingStatus label="Loading progression…" />
    );
  }

  const {
    prerequisites,
    required_by: dependents,
    available_through: {
      access_providers: routes,
      ancestry_routes: access,
      choices: incomingChoices,
    },
    choices,
    facts,
    direct_options,
    workspace_header,
  } = data.result;
  const origin = workspace_header?.selection?.provider.label;
  const qualifications =
    origin && !workspace_header?.selection?.choice.step?.spell
      ? [...new Set(["Through " + origin, ...(data.result.qualifications ?? [])])]
      : data.result.qualifications;
  const showAccessProviders = routes.entries.length > 0 || routes.next_offset != null;
  const showAncestryRoutes = access.entries.length > 0 || access.next_offset != null;
  const bothAccessRoutes =
    Boolean(incomingChoices?.length) || (showAccessProviders && showAncestryRoutes);
  const showDependents = Boolean(
    dependents?.entries.length || dependents?.next_offset != null,
  );
  function fixedSection(section: RecordListSection): ListPart | undefined {
    const standalone = (
      kind: "parent" | "class_features",
      body: ReactNode,
    ): ListPart => ({ ...describeSection(kind), standalone: true, body });
    switch (section.kind) {
      case "class":
        return standalone(
          "class_features",
          <ClassProgression value={section.family} context={root} />,
        );
      case "heritage":
        return standalone(
          "parent",
          <HeritageProgression value={section.family} context={root} />,
        );
      case "prerequisites":
        return {
          ...describeSection("prerequisites"),
          body: <RequirementList entries={prerequisites} context={root} />,
        };
      case "required-by":
        if (!showDependents) return;
        return {
          ...describeSection("required_by"),
          body: (
            <ProgressionResults
              selection={selection}
              context={withPrerequisites(root, selection, prerequisites)}
              initialPage={dependents}
            />
          ),
        };
      case "available-through":
        return {
          ...describeSection("providers"),
          body: (
            <>
              <ListLinks
                links={incomingChoices?.filter((link) => !link.step?.spell)}
                section="providers"
                visibleNotes={qualifications}
              />

              {showAccessProviders && (
                <>
                  {bothAccessRoutes && <h3>Access routes</h3>}
                  <AccessResults
                    selection={selection}
                    context={root}
                    initialPage={routes}
                  />
                </>
              )}
              {incomingChoices && (
                <SpellSources
                  links={incomingChoices}
                  provider={origin}
                  generation={context.generation}
                />
              )}
              {showAncestryRoutes && (
                <>
                  {bothAccessRoutes && <h3>Ancestry routes</h3>}
                  <AccessResults
                    selection={selection}
                    context={root}
                    ancestryRoutes
                    initialPage={access}
                  />
                </>
              )}
            </>
          ),
        };
      case "access-pool": {
        const notes = section.pool.selector
          ? selectorSummary(section.pool.selector)
          : section.pool.notes;
        return {
          ...describeSection(section.pool.kind, section.title),
          body: (
            <>
              {notes.map((note) => (
                <p key={note}>{note}</p>
              ))}
              <AccessResults
                selection={selection}
                context={root}
                pool={{ kind: "access", access_pool: section.pool.kind }}
                selectionNotes={
                  section.pool.kind === "selectable" ? section.pool.notes : undefined
                }
              />
            </>
          ),
        };
      }
    }
  }
  const fixed = layout.sections.map(fixedSection).filter((part) => part !== undefined);
  const lists = data.result.spell_lists;
  if (lists?.length)
    fixed.push({
      ...describeSection("spell_lists"),
      body: (
        <div className="spell-list-links">
          {lists.map((link) => (
            <ListLink key={link.witness} link={link} />
          ))}
        </div>
      ),
    });
  if (facts?.length)
    fixed.push({
      ...describeSection("facts"),
      body: <ListLinks links={facts} section="facts" />,
    });
  if (choices?.some((link) => !link.step?.spell))
    fixed.push({
      ...describeSection("choices"),
      body: (
        <ListLinks
          links={choices.filter((link) => !link.step?.spell)}
          section="choices"
        />
      ),
    });
  if (direct_options) {
    const { instructions } = direct_options;
    fixed.push({
      ...describeSection("direct_options"),
      body: (
        <>
          <Qualifications notes={instructions} />
          <DirectOptions
            first={direct_options}
            owner={{
              kind: "record",
              record_key: selection.record_key,
              visit_scope: context.visitScope,
            }}
            context={root}
          />
        </>
      ),
    });
  }
  const parts = [...fixed, ...connections.parts];
  const empty =
    !connections.pending &&
    !connections.providersPending &&
    !qualifications?.length &&
    parts.every((part) => !part.body) &&
    path.isSuccess &&
    !path.data.controls?.length &&
    !path.data.exits?.length &&
    !path.data.label &&
    !path.data.empty_reason;
  return (
    <div className="record-progression">
      {empty && (
        <p>
          No linked progression is available for this record.{" "}
          <ReadRecord navigation={selection} label={"Read " + data.record.title} />
        </p>
      )}
      <ProgressionPathSections
        generation={context.generation}
        parts={parts}
        target={target}
        context={path.data}
      >
        <Qualifications notes={qualifications} />
        {connections.providersPending && (
          <ProgressionListCount section="providers" count={0} partial />
        )}
      </ProgressionPathSections>
      {connections.pending && (
        <LoadingStatus
          label="Loading relationships…"
          className="progression-list-status"
        />
      )}
    </div>
  );
}
