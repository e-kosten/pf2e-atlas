import { ProgressionPathSections } from "./progressionContext";
import { progressionContextQuery } from "./progressionContextQueries";
import { useInfiniteQuery, useQuery } from "@tanstack/react-query";
import type { ProgressionTarget } from "../../app/progressionLocation";
import type {
  ProgressionChoiceSourceView,
  ProgressionSubjectView,
} from "../../generated/atlas";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import {
  ProgressionListCount,
  ProgressionReadStatus,
  type ListPart,
} from "./ProgressionListLayout";
import { ListLink, ListLinks, Qualifications } from "./ProgressionListLinks";
import {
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
  target: Exclude<ProgressionTarget, { kind: "record" }>;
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
  visitScope,
  caption,
  notes,
}: {
  caption?: RecordCaption;
  notes?: readonly string[];
  source: ProgressionChoiceSourceView;
  active: boolean;
  visitScope?: string;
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
        <Qualifications notes={notes} />
        {active ? (
          <div className="record-progression__meta" aria-current="true">
            Current path
          </div>
        ) : choice.visit_scope !== visitScope ? (
          <>
            <ListLink
              link={choice}
              accessibleLabel={
                "View options through " + label + (via ? " via " + via.label : "")
              }
            >
              View options
            </ListLink>
            {!!choice.option_count && (
              <div className="record-progression__meta">
                {optionSummary(choice.option_count)}
              </div>
            )}
          </>
        ) : null}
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
  const { read, query, sources, captionFor, partial } = useChoiceSources(
    overview,
    generation,
    target.key,
    target.visit_scope,
  );
  const path = useQuery(progressionContextQuery(target, generation));
  const current = target.kind === "choice" ? undefined : active;
  const providers = current ? sources.filter((row) => row !== current) : sources;
  const notes = providers[0]?.choice.qualifications;
  const shared =
    !partial &&
    providers.length > 1 &&
    !!notes?.length &&
    providers.every(
      (row) => JSON.stringify(row.choice.qualifications) === JSON.stringify(notes),
    );
  const parts: ListPart[] = [];
  if (providers.length || partial)
    parts.push({
      ...section("providers", current ? "Other paths" : undefined),
      stream: JSON.stringify(read.queryKey),
      body: (
        <>
          <ProgressionListCount
            section="providers"
            count={providers.length}
            partial={partial}
          />
          {!active && !overview.options && <p>Select a path to view its options.</p>}
          {shared && <Qualifications notes={notes} />}
          <ul
            className="record-progression__relations"
            data-progression-pages={JSON.stringify(read.queryKey)}
          >
            {providers.map((source) => (
              <SourceRow
                key={JSON.stringify([
                  source.choice.witness,
                  source.choice.visit_scope,
                  source.provider.subject,
                ])}
                source={source}
                caption={captionFor(source.provider)}
                notes={
                  shared
                    ? undefined
                    : source.choice.qualifications?.filter(
                        (note) =>
                          source !== active || !node.qualifications?.includes(note),
                      )
                }
                active={active === source}
                visitScope={
                  path.data?.anchor ? path.data.anchor.visit_scope : target.visit_scope
                }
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
    });
  if (node.facts?.length)
    parts.push({
      ...section("facts"),
      body: <ListLinks links={node.facts} section="facts" />,
    });
  if (options)
    parts.push({
      ...section("direct_options"),
      standalone: true,
      body: (
        <ChoiceOptions
          visit={visit}
          owner={target}
          provider={active?.provider.navigation?.record_key}
          generation={generation}
          first={options}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      ),
    });
  return (
    <div className="record-progression record-progression__compact-rows">
      <ProgressionPathSections
        generation={generation}
        parts={parts}
        optionsFirst={!!current || !!path.data?.maximum_levels?.length}
        target={target.kind === "requirement" ? undefined : target}
        context={target.kind === "requirement" ? undefined : path.data}
      >
        {current ? (
          <div className="record-progression__path-source">
            <div aria-current="true">
              Through <SourceRecord node={current.provider} />
              {current.via && (
                <>
                  {" "}
                  via <SourceRecord node={current.via} />
                </>
              )}
            </div>
            <Qualifications
              notes={[
                ...new Set([
                  ...(node.qualifications ?? []),
                  ...(current.choice.qualifications ?? []),
                ]),
              ]}
            />
          </div>
        ) : (
          <Qualifications notes={node.qualifications} />
        )}
        {target.kind === "choice" &&
          target.visit_scope &&
          !path.isPending &&
          !path.data?.exits?.length && (
            <p>
              <ProgressionSubjectLink
                subject={{ kind: "choice", key: target.key }}
                label={node.label}
              >
                View general choice
              </ProgressionSubjectLink>
            </p>
          )}
      </ProgressionPathSections>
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
  const read = choiceSourcesQuery(
    key,
    generation,
    scope,
    overview.sources,
    overview.node.subject.kind === "record" ? "choice" : overview.node.subject.kind,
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
          ...loaded.filter(
            (row) => row.choice.visit_scope !== active.choice.visit_scope,
          ),
        ]
      : loaded;
  const captionFor = recordCaptions(sources.map((row) => row.provider));
  const partial = !!(query.isFetching || query.error || query.hasNextPage);
  return { read, query, sources, captionFor, partial };
}

// Other sources are navigable, but only the active one owns an edge to this occurrence.
export function GraphChoiceSources({
  overview,
  generation,
  onReload,
}: PageProps & { overview: ChoiceOverview }) {
  const { node, active } = overview;
  const { query, sources, captionFor } = useChoiceSources(
    overview,
    generation,
    node.subject.kind === "record" ? "" : node.subject.key,
    node.visit_scope,
  );
  const path = useQuery(
    progressionContextQuery(
      { ...node.subject, visit_scope: node.visit_scope },
      generation,
    ),
  );
  const binding = path.data?.anchor ? path.data.anchor.visit_scope : node.visit_scope;
  const others = sources.filter(
    (s) => s !== active && (active || s.choice.visit_scope !== binding),
  );
  if (!others.length && !query.hasNextPage && !query.error) return null;
  const paths = (
    <>
      {!active && !overview.options && <p>Select a path to view its options.</p>}
      <ul className="record-progression__relations">
        {others.map((source) => (
          <SourceRow
            key={JSON.stringify([
              source.choice.witness,
              source.choice.visit_scope,
              source.provider.subject,
            ])}
            source={source}
            caption={captionFor(source.provider)}
            notes={source.choice.qualifications}
            active={false}
            visitScope={binding}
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
  return active ? (
    <details
      className="progression-graph__requirements"
      key={active.choice.visit_scope}
    >
      <summary>Other paths</summary>
      {paths}
    </details>
  ) : (
    <section className="progression-graph__requirements">
      <h5>Available through</h5>
      {paths}
    </section>
  );
}
