import { useInfiniteQuery } from "@tanstack/react-query";
import type { ProgressionTarget } from "../../app/progressionLocation";
import type {
  ProgressionChoiceSourceView,
  ProgressionSubjectView,
} from "../../generated/atlas";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import {
  ProgressionListCount,
  ProgressionSections,
  ProgressionReadStatus,
  type ListPart,
} from "./ProgressionListLayout";
import { ListLink, ListLinks, Qualifications } from "./ProgressionListLinks";
import {
  ProgressionDisclosure,
  ProgressionRelationshipIdentity,
  ReadRecord,
  optionSummary,
} from "./ProgressionRelationship";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { useCompleteList } from "./progressionListReads";
import { recordCaptions, type RecordCaption } from "./progressionRecordIdentity";
import { ChoiceOptions } from "./RecordProgression";
import { section } from "./progressionSections";
import { choiceSourcesQuery, type ChoiceOverview } from "./recordExploreQueries";

type PageProps = { generation: string; onReload?: () => void; reloadLabel?: string };
type ChoiceProps = PageProps & {
  visit: string;
  overview: ChoiceOverview;
  target: Extract<ProgressionTarget, { kind: "choice" }>;
};

function SourceRecord({ node }: { node: ProgressionSubjectView }) {
  return (
    <>
      <ProgressionSubjectLink
        subject={node.subject}
        visitScope={node.visit_scope}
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
            visitScope={provider.visit_scope}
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
          <>
            <ListLink
              link={choice}
              accessibleLabel={
                "View options through " + label + (via ? " via " + via.label : "")
              }
            >
              View options
            </ListLink>
            {choice.option_count && (
              <div className="record-progression__meta">
                {optionSummary(choice.option_count)}
              </div>
            )}
          </>
        )}
      </ProgressionRelationshipIdentity>
    </li>
  );
}

export function ChoiceList({
  visit,
  target,
  overview,
  generation,
  onReload,
  reloadLabel,
}: ChoiceProps) {
  const { active, node, options } = overview;
  const { read, query, sources, captionFor, partial, notes, shared } = useChoiceSources(
    overview,
    generation,
    target.key,
    target.visit_scope,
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
                key={source.choice.visit_scope}
                source={source}
                caption={captionFor(source.provider)}
                shared={shared}
                active={active?.choice.visit_scope === source.choice.visit_scope}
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
      {target.visit_scope && (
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

function useChoiceSources(
  overview: ChoiceOverview,
  generation: string,
  key: string,
  scope?: string,
) {
  const { active } = overview;
  const read = choiceSourcesQuery(key, generation, scope, overview.sources);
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
          ...loaded.filter(
            (row) => row.choice.visit_scope !== active.choice.visit_scope,
          ),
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

  return { read, query, sources, captionFor, partial, notes, shared };
}

// Other sources are navigable, but only the active one owns an edge to this occurrence.
export function GraphChoiceSources({
  overview,
  generation,
  onReload,
  open,
  onOpenChange,
}: PageProps & {
  overview: ChoiceOverview;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const { node, active } = overview;
  const { query, sources, captionFor } = useChoiceSources(
    overview,
    generation,
    node.subject.kind === "choice" ? node.subject.key : "",
    node.visit_scope,
  );
  const others = sources.filter(
    (s) => s.choice.visit_scope !== active?.choice.visit_scope,
  );
  if (!others.length && !query.hasNextPage && !query.error) return null;
  const paths = (
    <>
      {!active && <p>Select a path to view its options.</p>}
      <ul className="record-progression__relations">
        {others.map((source) => (
          <SourceRow
            key={source.choice.visit_scope}
            source={source}
            caption={captionFor(source.provider)}
            shared={false}
            active={false}
          />
        ))}
      </ul>
      <ProgressionReadStatus
        error={query.error}
        retry={() => void query.fetchNextPage()}
        onReload={onReload}
        pending={query.hasNextPage}
      />
    </>
  );
  return (
    <section className="progression-graph__requirements">
      {active ? (
        <ProgressionDisclosure
          label="Other paths"
          open={open}
          onOpenChange={onOpenChange}
        >
          {paths}
        </ProgressionDisclosure>
      ) : (
        <>
          <h5>Available through</h5>
          {paths}
        </>
      )}
    </section>
  );
}
