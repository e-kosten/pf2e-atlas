import { useLayoutEffect } from "react";
import { useInfiniteQuery, useQueryClient } from "@tanstack/react-query";
import type { ProgressionTarget } from "../../app/progressionLocation";
import { useAtlasRouter } from "../../app/router";
import type {
  ProgressionChoiceSourceView,
  ProgressionSubjectView,
} from "../../generated/atlas";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import {
  ProgressionListCount,
  ProgressionListLayout,
  ProgressionSections,
  ProgressionReadStatus,
  type ListPart,
} from "./ProgressionListLayout";
import { ListLink, ListLinks, Qualifications } from "./ProgressionListLinks";
import { ProgressionRelationshipIdentity, ReadRecord } from "./ProgressionRelationship";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { useCompleteList } from "./progressionListReads";
import { recordCaptions, type RecordCaption } from "./progressionRecordIdentity";
import { ChoiceOptions } from "./RecordProgression";
import { section } from "./progressionSections";
import { retainProgressionVisit, scopeProgressionVisit } from "./progressionVisit";
import { choiceSourcesQuery, type ChoiceOverview } from "./recordExploreQueries";
import type { WorkspaceProgressionLayout } from "./ProgressionModeControl";

type PageProps = { generation: string; onReload?: () => void; reloadLabel?: string };
type ChoiceProps = PageProps & {
  visit: string;
  overview: ChoiceOverview;
  target: Extract<ProgressionTarget, { kind: "choice" }>;
};

export function ChoiceProgression({
  renderLayout,
  visit,
  ...props
}: ChoiceProps & {
  renderLayout: WorkspaceProgressionLayout;
}) {
  const router = useAtlasRouter(),
    client = useQueryClient();
  const { generation, target } = props;
  useLayoutEffect(
    () =>
      retainProgressionVisit(
        router,
        client,
        scopeProgressionVisit(router, visit),
        generation,
        target,
      ),
    [router, client, visit, generation, target],
  );
  return renderLayout(
    null,
    <div className="record-progression__view" data-mode="list">
      <ProgressionListLayout
        queryKey={["progression-choice", generation, target.key, target.list_scope]}
      >
        <ChoiceList {...props} visit={visit} />
      </ProgressionListLayout>
    </div>,
  );
}

function SourceRecord({ node }: { node: ProgressionSubjectView }) {
  return (
    <>
      <ProgressionSubjectLink
        subject={node.subject}
        listScope={node.list_scope}
        label={node.label}
      >
        {node.label}
      </ProgressionSubjectLink>
      {node.navigation && (
        <ReadRecord navigation={node.navigation} label={"Read " + node.label} />
      )}
    </>
  );
}

function SourceRow({
  source,
  active,
  caption,
  shared,
}: {
  caption?: RecordCaption;
  shared: boolean;
  source: ProgressionChoiceSourceView;
  active: boolean;
}) {
  const { provider, via, choice } = source;
  const label = caption?.disambiguates
    ? provider.label + " · " + caption.text
    : provider.label;
  return (
    <li className="record-progression__relation">
      <ProgressionRelationshipIdentity
        title={
          <ProgressionSubjectLink
            subject={provider.subject}
            listScope={provider.list_scope}
            label={provider.label}
            accessibleLabel={label}
          >
            {provider.label}
          </ProgressionSubjectLink>
        }
        actions={
          provider.navigation && (
            <ReadRecord navigation={provider.navigation} label={"Read " + label} />
          )
        }
        facts={caption ? [caption.text] : undefined}
        level={provider.level}
      >
        {via && (
          <div className="record-progression__meta">
            Through <SourceRecord node={via} />
          </div>
        )}
        {!shared && <Qualifications notes={choice.qualifications} />}
        {active ? (
          <strong aria-current="true">Current path</strong>
        ) : (
          <ListLink
            link={choice}
            accessibleLabel={
              "View options through " + label + (via ? " via " + via.label : "")
            }
          >
            View options
          </ListLink>
        )}
      </ProgressionRelationshipIdentity>
    </li>
  );
}

function ChoiceList({
  visit,
  target,
  overview,
  generation,
  onReload,
  reloadLabel,
}: ChoiceProps) {
  const { active, node, options } = overview;
  const read = choiceSourcesQuery(
    target.key,
    generation,
    target.list_scope,
    overview.sources,
  );
  const query = useInfiniteQuery(read);
  useCompleteList(read.queryKey, query);
  const loaded = query.data.pages.flatMap((page) => page.entries);
  // The active path can arrive before its page of providers. Keep it in a
  // stable position throughout paging without duplicating its contribution.
  const sources = isArtifactGenerationChanged(query.error)
    ? []
    : active
      ? [
          active,
          ...loaded.filter((row) => row.choice.list_scope !== active.choice.list_scope),
        ]
      : loaded;
  const captionFor = recordCaptions(sources.map((row) => row.provider));
  const partial = !!(query.isFetching || query.error || query.hasNextPage);
  const notes = sources[0]?.choice.qualifications;
  const shared =
    !partial &&
    sources.length > 1 &&
    !!notes?.length &&
    sources.every(
      (row) => JSON.stringify(row.choice.qualifications) === JSON.stringify(notes),
    );
  const parts: ListPart[] = [
    {
      ...section("providers"),
      stream: JSON.stringify(read.queryKey),
      body: (
        <>
          <ProgressionListCount
            section="providers"
            count={sources.length}
            partial={partial}
          />
          {!active && <p>Select a path to view its options.</p>}
          {shared && <Qualifications notes={notes} />}
          <ul
            className="record-progression__relations"
            data-progression-pages={JSON.stringify(read.queryKey)}
          >
            {sources.map((source) => (
              <SourceRow
                key={source.choice.list_scope}
                source={source}
                caption={captionFor(source.provider)}
                shared={shared}
                active={active?.choice.list_scope === source.choice.list_scope}
              />
            ))}
          </ul>
          <ProgressionReadStatus
            error={query.error}
            retry={() => void query.fetchNextPage()}
            onReload={onReload}
            reloadLabel={reloadLabel}
            pending={query.hasNextPage}
          />
        </>
      ),
    },
  ];
  if (node.facts?.length)
    parts.push({
      ...section("facts"),
      body: <ListLinks links={node.facts} section="facts" />,
    });
  if (active && options)
    parts.push({
      ...section("direct_options"),
      body: (
        <ChoiceOptions
          visit={visit}
          owner={target}
          provider={active.provider.navigation?.record_key}
          generation={generation}
          first={options}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      ),
    });
  return (
    <div className="record-progression record-progression__compact-rows">
      <Qualifications notes={node.qualifications} />
      {target.list_scope && (
        <p>
          <ProgressionSubjectLink
            subject={{ kind: "choice", key: target.key }}
            label={node.label}
          >
            View general choice
          </ProgressionSubjectLink>
        </p>
      )}
      <ProgressionSections parts={parts} />
    </div>
  );
}
