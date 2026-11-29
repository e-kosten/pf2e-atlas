import { useAtlasRouter } from "../../app/router";
import { referenceExternalUrl } from "./recordReferenceDestination";
import { useReferenceRecordNavigation as useContextualReference } from "./ReferenceHelp";
import { referenceQueryMeta } from "../queries/referenceQueries";
import { SimilarityFailure } from "../search/SimilarityFailure";
import {
  documentSeed,
  seedCriteria,
  seedSearchFields,
} from "../search/similaritySource";
import {
  similarityPartsQueryOptions,
  useRememberSimilaritySource,
} from "../search/similarityQueries";
import { AtlasModal as Modal } from "../ui/overlays/AtlasModal";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { navigateDestination } from "../../app/navigation";
import { recordDestination, searchDestination } from "../../app/destinations";
import { Button, Collapse, Empty, Tabs, Typography } from "antd";
import { LoadingStatus } from "../ui/LoadingStatus";
import { useEffect, useState } from "react";
import { Columns2 } from "lucide-react";
import { SearchPreviewRows } from "./SearchPreviewRows";
import { ReferenceResult } from "./ReferenceResult";
import { useQuery } from "@tanstack/react-query";
import DOMPurify from "dompurify";
import { AtlasApiError, getRelatedRecords, searchPage } from "../../api/atlasApi";
import { useSearchProfile } from "../search/SearchProfileContext";
import {
  hasCoreSourcePreference,
  preferredSourceSections,
  similarityFromPreferences,
} from "../search/similarityState";
import { SearchProfileNotice } from "../search/SearchProfileNotice";
import { searchExecution } from "../search/searchExecution";
import {
  assertSearchIdentity,
  assertSimilarityResultSource,
  assertSimilarityIdentity,
} from "../search/searchIdentity";
import { currentSearchLocation } from "../../app/searchLocation";
import {
  DEFAULT_SEARCH_STATE,
  browseSortForRankedSearch,
  decodeSearchStateFromParams,
  searchStateQueryString,
} from "../filters/searchState";
import { linkLeaf } from "../filters/linkPredicates";
import type {
  RecordDetailView,
  RecordSummaryView,
  RecordNavigationView,
  VariantFamilyView,
} from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
import {
  RemasterInformation,
  SourceRemasterInformation,
  type RemasterReferencePart,
} from "./RemasterInformation";
import { RecordDetailPane } from "./RecordDetailPane";
import { NamedCreatureLinkRows } from "./RecordPresentation";
import { useRecordDetail } from "./useRecordDetail";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
import { relationshipSearchRoute } from "./relationshipSearch";
import { ExploreSearchAction } from "./ExploreSearchAction";
import { CreatureScenarioChoices } from "./CreatureScenarioChoices";
import { useRecordExploreLocation } from "./recordExploreLocation";
import { RecordProgression } from "./RecordProgression";

type ExploreProps = {
  detail: RecordDetailView;
  onReference: RecordReferenceHandler;
  onReload?: () => void;
  reloadLabel?: string;
};

export function RelatedRecords(props: ExploreProps) {
  const related = useRelated(props.detail);
  const {
    mode,
    tab: active,
    setTab: setActive,
    resetUnavailableVersions,
  } = useRecordExploreLocation();
  const graph = related.data?.references;
  const unknown = !graph || graph.kind === "error" || graph.kind === "unavailable";
  const hasIncoming = unknown || (graph.kind === "content" && graph.content.incoming);
  const hasOutgoing =
    unknown ||
    (graph.kind === "content" &&
      (graph.content.outgoing || graph.content.additional_outgoing.length > 0));
  const creatureFamily = props.detail.creature_family;
  const currentCreature = props.detail.record.record_key;
  const namedCreature = creatureFamily?.named_creatures.some(
    (record) => record.record_key === currentCreature,
  );
  const creatureVersions =
    !namedCreature &&
    creatureFamily?.versions.some((record) => record.record_key !== currentCreature);
  const versions =
    creatureVersions ||
    Boolean(props.detail.creature_link_placement?.version_record_keys.length) ||
    props.detail.has_remaster_versions ||
    related.data?.show_versions;
  useEffect(() => {
    if (
      mode === "explore" &&
      active === "versions" &&
      related.isSuccess &&
      versions === false
    )
      resetUnavailableVersions();
  }, [mode, active, related.isSuccess, versions, resetUnavailableVersions]);
  const items = [
    ...(versions || (related.isPending && active === "versions") || related.error
      ? [{ key: "versions", label: "Versions", children: <Versions {...props} /> }]
      : []),
    ...(hasIncoming
      ? [
          {
            key: "incoming",
            label: "Referenced by",
            children: <ReferencePreview {...props} incoming />,
          },
        ]
      : []),
    ...(hasOutgoing
      ? [
          {
            key: "outgoing",
            label: "References",
            children: <ReferencePreview {...props} incoming={false} />,
          },
        ]
      : []),
    ...(props.detail.progression || active === "progression"
      ? [
          {
            key: "progression",
            label: "Progression",
            children: (
              <RecordProgression
                detail={props.detail}
                onReference={props.onReference}
                onReload={props.onReload}
                reloadLabel={props.reloadLabel}
              />
            ),
          },
        ]
      : []),
    { key: "similar", label: "Similar", children: <SimilarPreview {...props} /> },
  ];
  const waitingForDefault = related.isPending && !versions && active === undefined;
  return (
    <section className="record-explore" aria-label="Explore record">
      {waitingForDefault ? (
        <LoadingStatus label="Checking versions…" />
      ) : (
        <Tabs
          activeKey={items.some((item) => item.key === active) ? active : items[0].key}
          onChange={setActive}
          more={{ trigger: ["click"] }}
          animated={false}
          destroyOnHidden
          items={items}
        />
      )}
    </section>
  );
}

function QueryError({
  title = "Unable to load connections",
  error,
  retry,
  onReload,
  reloadLabel = "Reload record",
}: {
  title?: string;
  error: Error;
  retry: () => void;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const reload =
    isArtifactGenerationChanged(error) ||
    (error instanceof AtlasApiError &&
      error.appError?.recoverable_action === "reload_record");
  return (
    <ErrorNotice
      error={error}
      title={title}
      action={
        <Button
          size="small"
          onClick={reload ? onReload : retry}
          disabled={reload && !onReload}
        >
          {reload ? reloadLabel : "Retry"}
        </Button>
      }
    />
  );
}

function useReferencePreview(detail: RecordDetailView, incoming: boolean) {
  const profile = useSearchProfile();
  const execution = searchExecution(profile, "list_records");
  const filter = linkLeaf(
    {
      direction: incoming ? "incoming" : "outgoing",
      selection: detail.selected,
      include_contents: detail.selected.embedded_path.length === 0,
    },
    "record-explore-reference",
  );
  const query = useQuery({
    meta: referenceQueryMeta,
    queryKey: [
      "record-reference-preview",
      filter,
      detail.artifact_generation,
      execution.profile,
    ],
    staleTime: Infinity,
    enabled: !profile.loading && execution.ready,
    queryFn: async ({ signal }) => {
      const page = await searchPage(
        {
          result_detail: "evidence",
          search_profile: execution.profile,
          criteria: { kind: "list_records", filter },
          page: { number: 1, size: 5 },
          expected_artifact_generation: detail.artifact_generation,
        },
        signal,
      );
      assertSearchIdentity(page, execution.profile, detail.artifact_generation);
      return page;
    },
  });
  return { query, filter };
}

function ReferencePreview({
  detail,
  incoming,
  onReference,
  onReload,
  reloadLabel,
}: ExploreProps & { incoming: boolean }) {
  const atlasRouter = useAtlasRouter();
  const { query, filter } = useReferencePreview(detail, incoming);
  const profile = useSearchProfile();
  const data = isArtifactGenerationChanged(query.error) ? undefined : query.data;
  return (
    <div className="record-explore__task">
      <ExploreSearchAction
        route={relationshipSearchRoute(filter, profile.id, atlasRouter)}
        browseSort={
          currentSearchLocation(atlasRouter)
            ? atlasRouter.latestLocation.state.atlasSearchBrowseSort
            : undefined
        }
        summary={
          data
            ? `${data.rows.length} of ${data.page.total.toString()} ${data.page.total === 1 ? "record" : "records"}`
            : undefined
        }
      >
        {incoming ? "Search referring records" : "Search referenced records"}
      </ExploreSearchAction>
      {profile.error && <SearchProfileNotice />}
      {query.isPending && !profile.error && (
        <LoadingStatus label="Loading references…" />
      )}
      {query.error && (
        <QueryError
          error={query.error}
          retry={() => void query.refetch()}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      )}
      {data &&
        (data.rows.length ? (
          <SearchPreviewRows
            page={data}
            filter={filter}
            onReference={onReference}
            onReload={onReload}
          />
        ) : (
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description={
              incoming ? "No records reference this entry." : "No linked records found."
            }
          />
        ))}
      {!incoming && (
        <OtherReferences
          detail={detail}
          onReference={onReference}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      )}
    </div>
  );
}

function useRelated(detail: RecordDetailView) {
  const query = useQuery({
    meta: referenceQueryMeta,
    queryKey: ["related", detail.selected, detail.artifact_generation],
    staleTime: Infinity,
    retryOnMount: false,
    queryFn: ({ signal }) =>
      getRelatedRecords(
        { selection: detail.selected, artifact_generation: detail.artifact_generation },
        signal,
      ),
  });
  return {
    ...query,
    data: isArtifactGenerationChanged(query.error) ? undefined : query.data,
  };
}

function OtherReferences({ detail, onReload, reloadLabel }: ExploreProps) {
  const related = useRelated(detail);
  const graph = related.data?.references;
  const other = graph?.kind === "content" ? graph.content.additional_outgoing : [];
  if (related.error)
    return (
      <QueryError
        error={related.error}
        retry={() => void related.refetch()}
        onReload={onReload}
        reloadLabel={reloadLabel}
      />
    );
  if (graph?.kind === "error")
    return (
      <ErrorNotice
        error={graph.error}
        compact
        title="Additional references could not be checked"
      />
    );
  if (!other.length) return null;
  return (
    <div className="record-explore__other">
      <h3>Other references</h3>
      <ul>
        {other.map((entry, index) => {
          const url = referenceExternalUrl(entry.destination);
          return (
            <li key={index}>
              {url && DOMPurify.isValidAttribute("a", "href", url) ? (
                <Typography.Link href={url} target="_blank" rel="noopener noreferrer">
                  External reference
                </Typography.Link>
              ) : (
                <Typography.Text type="secondary">
                  This reference is unavailable in the current collection.
                </Typography.Text>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function VersionCard({
  record,
  onReference,
  onCompare,
  context,
}: {
  record: RecordSummaryView;
  onReference: RecordReferenceHandler;
  onCompare?: () => void;
  context?: string;
}) {
  return (
    <div role="listitem">
      <ReferenceResult
        row={{ record, matches: [], relationship_evidence: [] }}
        selected={false}
        disabled={false}
        onPreview={(anchor) => onReference(record.record_key, anchor)}
        context={context}
        actions={
          onCompare && (
            <Button
              size="small"
              icon={<Columns2 size={14} aria-hidden="true" />}
              onClick={onCompare}
            >
              Compare
            </Button>
          )
        }
      />
    </div>
  );
}

function FamilyVersions({
  family,
  choices,
  onReference,
  onCompare,
}: {
  family: VariantFamilyView;
  choices: { record: RecordSummaryView; qualifier?: string }[];
  onReference: RecordReferenceHandler;
  onCompare: (key: string) => void;
}) {
  const cards = (members: typeof choices) => (
    <div className="record-explore__results" role="list">
      {members.map(({ record, qualifier }) => (
        <VersionCard
          key={record.record_key}
          record={record}
          context={qualifier}
          onReference={onReference}
          onCompare={() => onCompare(record.record_key)}
        />
      ))}
    </div>
  );
  if (family.kind === "general") {
    return (
      <section>
        <h3>{family.heading}</h3>
        {cards(family.members)}
      </section>
    );
  }
  const byKey = new Map(choices.map((choice) => [choice.record.record_key, choice]));
  const select = (keys: string[]) =>
    keys.flatMap((key) => {
      const choice = byKey.get(key);
      return choice ? [choice] : [];
    });
  const others = select(family.other_combinations);
  const general = family.general;
  return (
    <>
      {family.slices.map((slice) => (
        <section key={slice.members[0]}>
          <h3>{slice.heading}</h3>
          {cards(select(slice.members))}
        </section>
      ))}
      {general && (
        <section>
          <h3>Variant overview</h3>
          <div className="record-explore__results" role="list">
            <VersionCard record={general} onReference={onReference} />
          </div>
        </section>
      )}
      {others.length > 0 && (
        <Collapse
          className="record-explore__combinations"
          items={[
            {
              key: "other-combinations",
              label: `Other variants (${others.length})`,
              children: cards(others),
            },
          ]}
        />
      )}
    </>
  );
}

function Versions({ detail, onReference, onReload, reloadLabel }: ExploreProps) {
  const atlasRouter = useAtlasRouter();
  const related = useRelated(detail);
  const [comparison, setComparison] = useState<{
    target: string;
    open: boolean;
  } | null>(null);
  const comparableRoot = (target: RecordNavigationView) =>
    !detail.selected.embedded_path.length &&
    !detail.selected.field &&
    !detail.selected_fields?.length &&
    !target.embedded_path.length &&
    !target.field &&
    target.record_key !== detail.selected.record_key;
  const direct = related.data ? detail.remaster_relationships : undefined;
  const source = related.data ? detail.source_remaster_context : undefined;
  const sourceRelationships =
    source?.kind === "content" ? source.content.relationships : undefined;
  const comparisonTargets = [direct, sourceRelationships]
    .flatMap((category) =>
      category?.kind === "content" ? category.content.relationships : [],
    )
    .flatMap((relationship) => relationship.parts)
    .filter((part) => part.kind === "reference" && comparableRoot(part.navigation));
  const compareReferences = (references: RemasterReferencePart[]) => {
    const targets = references.filter(({ navigation }) => comparableRoot(navigation));
    if (!targets.length) return null;
    return targets.map((target) => (
      <Button
        key={JSON.stringify(target.navigation)}
        size="small"
        icon={<Columns2 size={14} aria-hidden="true" />}
        onClick={() =>
          setComparison({ target: target.navigation.record_key, open: true })
        }
      >
        {comparisonTargets.length > 1 ? `Compare ${target.label}` : "Compare"}
      </Button>
    ));
  };
  const relationships = direct;
  const variants = related.data?.variants;
  const family = related.data?.family_context;
  const creatureFamily = detail.creature_family;
  const current = detail.record.record_key;
  const named = creatureFamily?.named_creatures.some(
    (record) => record.record_key === current,
  );
  const creatureVersions = named
    ? []
    : (creatureFamily?.versions.filter((record) => record.record_key !== current) ??
      []);
  const versionLinkKeys = detail.creature_link_placement?.version_record_keys ?? [];
  const namedVersionLinks = (detail.named_creature_links?.named ?? []).filter((link) =>
    versionLinkKeys.includes(link.record_key),
  );

  const verified = variants?.kind === "content" && variants.content.verified;
  const variantLabels = new Map(
    verified && variants.kind === "content"
      ? variants.content.evidence.map(({ record_key, qualifier }) => [
          record_key,
          qualifier,
        ])
      : [],
  );
  const choices =
    variants?.kind === "content"
      ? variants.content.variants.filter(
          (record) => record.record_key !== detail.record.record_key,
        )
      : [];
  return (
    <div className="record-explore__task">
      {related.isLoading && <LoadingStatus label="Checking versions…" />}
      {related.error && (
        <QueryError
          error={related.error}
          retry={() => void related.refetch()}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      )}
      {!family && !creatureVersions.length && variants?.kind === "error" ? (
        <ErrorNotice
          error={variants.error}
          compact
          title="Variants could not be checked"
          action={
            <Button size="small" onClick={() => void related.refetch()}>
              Retry
            </Button>
          }
        />
      ) : !family && !creatureVersions.length && variants?.kind === "unavailable" ? (
        <Typography.Paragraph type="secondary">{variants.reason}</Typography.Paragraph>
      ) : null}
      {relationships && (
        <RemasterInformation
          category={relationships}
          onReference={onReference}
          onReload={onReload}
          referenceActions={compareReferences}
          showExplanations={false}
        />
      )}
      <SourceRemasterInformation
        category={source}
        onReference={onReference}
        onReload={onReload}
        referenceActions={compareReferences}
        showExplanations={false}
      />
      <NamedCreatureLinkRows
        links={detail.named_creature_links}
        include={(key) => versionLinkKeys.includes(key)}
        onReference={onReference}
        contextFor={(key) => {
          const link = namedVersionLinks.find((entry) => entry.record_key === key);
          if (
            !link ||
            !namedVersionLinks.some(
              (entry) => entry !== link && entry.title === link.title,
            )
          )
            return undefined;
          const record = creatureFamily?.named_creatures.find(
            (entry) => entry.record_key === key,
          );
          return (
            record?.creature_display?.scenario_context ??
            record?.level_label ??
            undefined
          );
        }}
      />
      {creatureVersions.length > 0 && detail.creature_family?.version_context && (
        <>
          <CreatureScenarioChoices detail={detail} />
          <FamilyVersions
            family={detail.creature_family.version_context}
            choices={creatureVersions.map((record) => ({ record }))}
            onReference={(recordKey) =>
              navigateDestination(
                recordDestination({ recordKey }),
                undefined,
                atlasRouter,
              )
            }
            onCompare={(target) => setComparison({ target, open: true })}
          />
        </>
      )}
      {family ? (
        <FamilyVersions
          family={family}
          choices={choices.map((record) => ({
            record,
            qualifier: variantLabels.get(record.record_key),
          }))}
          onReference={onReference}
          onCompare={(target) => setComparison({ target, open: true })}
        />
      ) : (
        creatureVersions.length === 0 &&
        choices.length > 0 && (
          <section>
            <h3>{verified ? "Variants" : "Possible variants"}</h3>
            {variants?.kind === "content" && variants.content.ambiguous && (
              <Typography.Paragraph type="secondary">
                Some matches are uncertain. Compare them to check how they differ.
              </Typography.Paragraph>
            )}
            <div className="record-explore__results" role="list">
              {choices.map((record) => (
                <VersionCard
                  key={record.record_key}
                  record={record}
                  context={variantLabels.get(record.record_key)}
                  onReference={onReference}
                  onCompare={() =>
                    setComparison({ target: record.record_key, open: true })
                  }
                />
              ))}
            </div>
            {variants?.kind === "content" && variants.content.truncated && (
              <Typography.Paragraph type="secondary">
                More possible variants may exist.
              </Typography.Paragraph>
            )}
          </section>
        )
      )}
      {!family &&
        !detail.creature_family &&
        relationships?.kind === "empty" &&
        variants?.kind === "empty" &&
        (!detail.source_remaster_context ||
          detail.source_remaster_context.kind === "empty") && (
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description="No other editions or variants found."
          />
        )}
      {comparison && (
        <Comparison
          source={detail.record.record_key}
          target={comparison.target}
          generation={detail.artifact_generation}
          reloadLabel={reloadLabel}
          onReload={
            onReload &&
            (() => {
              setComparison(null);
              onReload();
            })
          }
          open={comparison.open}
          onClose={() => setComparison({ ...comparison, open: false })}
          onAfterClose={() => setComparison(null)}
        />
      )}
    </div>
  );
}

function SimilarPreview({ detail, onReference, onReload, reloadLabel }: ExploreProps) {
  const atlasRouter = useAtlasRouter();
  const seed = documentSeed(detail.selected);
  useRememberSimilaritySource(seed, {
    title: detail.presentation.identity.title,
    generation: detail.artifact_generation,
    parentTitle: detail.record.title,
  });
  const profile = useSearchProfile();
  const similarity = similarityFromPreferences(profile.preferences.recordSimilarity);
  const needsFamily =
    !seed.embedded_path?.length &&
    similarity.method !== "baseline" &&
    hasCoreSourcePreference(profile.preferences);
  const seedInventory = useQuery({
    ...similarityPartsQueryOptions(seed, profile.id, detail.artifact_generation),
    enabled: needsFamily && profile.id !== null && profile.storedVectors,
  });
  const inventoryGenerationChanged = isArtifactGenerationChanged(seedInventory.error);
  const inventory = inventoryGenerationChanged ? undefined : seedInventory.data;
  const sourceSections =
    similarity.method === "baseline"
      ? undefined
      : inventory?.core
        ? preferredSourceSections(profile.preferences, inventory.core.family)
        : "all";
  const searchLocation = currentSearchLocation(atlasRouter);
  const currentSearch =
    searchLocation !== null
      ? decodeSearchStateFromParams(
          new URLSearchParams(searchLocation.query),
          "search",
          profile.preferences,
        )
      : null;
  const searchContent =
    currentSearch?.searchContent ?? profile.preferences.searchContent;
  const similar = useQuery({
    meta: referenceQueryMeta,
    queryKey: [
      "similar-preview",
      seed,
      detail.artifact_generation,
      profile.id,
      similarity,
      sourceSections,
      searchContent,
    ],
    enabled:
      profile.id !== null &&
      profile.storedVectors &&
      (!needsFamily || inventory !== undefined),
    staleTime: Infinity,
    queryFn: async ({ signal }) => {
      const page = await searchPage(
        {
          result_detail: "evidence",
          search_profile: profile.id ?? undefined,
          criteria: {
            kind: "similar_records",
            ...seedCriteria(seed),
            filter: null,
            similarity,
            source_sections: sourceSections,
            search_content: searchContent,
          },
          page: { number: 1, size: 5 },
          expected_artifact_generation: detail.artifact_generation,
        },
        signal,
      );
      assertSearchIdentity(page, profile.id, detail.artifact_generation, {
        kind: "relevance",
      });
      assertSimilarityResultSource(page, seed);
      assertSimilarityIdentity(page, similarity, sourceSections, searchContent);
      return page;
    },
  });
  const changedGeneration =
    inventoryGenerationChanged || isArtifactGenerationChanged(similar.error);
  const data = changedGeneration ? undefined : similar.data;
  const previewError = seedInventory.error ?? similar.error;
  const browseSort = currentSearch
    ? browseSortForRankedSearch(
        currentSearch,
        atlasRouter.latestLocation.state.atlasSearchBrowseSort,
      )
    : undefined;
  const comparisonSearch = {
    ...(currentSearch ?? DEFAULT_SEARCH_STATE),
    sort: undefined,
    query: "",
    mode: "similar_records" as const,
    ...seedSearchFields(seed),
    similarity,
    searchContent,
    sourceSections,
    similarityGeneration: undefined,
  };
  const destination = (state: typeof DEFAULT_SEARCH_STATE) =>
    searchDestination({
      selectedRecordKey: null,
      query: searchStateQueryString(state, profile.id ?? profile.pendingUrlProfile),
    });
  const route = destination(comparisonSearch);
  return (
    <div className="record-explore__task">
      <ExploreSearchAction
        route={route}
        summary="Top matches"
        browseSort={browseSort}
        disabled={
          profile.keywordSearch || changedGeneration || (needsFamily && !inventory)
        }
      >
        Search similar records
      </ExploreSearchAction>
      {!profile.storedVectors && <SearchProfileNotice similar />}
      {similar.isFetching && (
        <div className={similar.data ? "detail-refresh" : undefined}>
          <LoadingStatus label="Loading similar records…" />
        </div>
      )}
      {previewError && (
        <SimilarityFailure
          seed={seed}
          search={comparisonSearch}
          error={previewError}
          generation={detail.artifact_generation}
          parentTitle={detail.record.title}
          onRecover={(state, open) => {
            void atlasRouter.navigate({
              ...destination(state),
              state: {
                atlasSearchBrowseSort: browseSort,
                atlasComparisonControl: open ? { seed, open } : undefined,
              },
            });
          }}
          fallback={
            <QueryError
              title={
                seedInventory.error
                  ? "Couldn’t load comparison sections"
                  : "Couldn’t load similar records"
              }
              error={previewError}
              retry={() =>
                void (seedInventory.error ? seedInventory.refetch() : similar.refetch())
              }
              onReload={onReload}
              reloadLabel={reloadLabel}
            />
          }
        />
      )}
      {data &&
        (data.rows.length ? (
          <>
            <SearchPreviewRows
              page={data}
              onReference={onReference}
              onReload={onReload}
            />
          </>
        ) : (
          <Empty
            image={Empty.PRESENTED_IMAGE_SIMPLE}
            description="No similar records found."
          />
        ))}
    </div>
  );
}
function Comparison({
  source,
  target,
  generation,
  onReload,
  reloadLabel = "Reload record",
  open,
  onClose,
  onAfterClose,
}: {
  source: string;
  target: string;
  generation: string;
  onReload?: () => void;
  reloadLabel?: string;
  open: boolean;
  onClose: () => void;
  onAfterClose: () => void;
}) {
  const reference = useContextualReference();
  const left = useRecordDetail(source, undefined, generation);
  const right = useRecordDetail(target, undefined, generation);
  const navigate: RecordReferenceHandler = (recordKey, anchor, selection, landing) => {
    if (reference) {
      reference(recordKey, anchor, selection, landing);
      return;
    }
    navigateDestination(
      recordDestination({
        recordKey,
        selection,
      }),
    );
  };
  return (
    <Modal
      layout="browse"
      title="Variant comparison"
      styles={{ body: { display: "flex", overflow: "hidden" } }}
      open={open}
      afterClose={onAfterClose}
      footer={null}
      onCancel={onClose}
      width="min(90vw, calc(2 * var(--document-measure) + 6 * var(--space-section) + var(--panel-gap)))"
    >
      <div className="record-comparison">
        <RecordDetailPane
          detail={left.data}
          loading={left.isLoading || left.isFetching}
          error={left.error}
          onRetry={
            isArtifactGenerationChanged(left.error)
              ? onReload
              : () => void left.refetch()
          }
          retryLabel={isArtifactGenerationChanged(left.error) ? reloadLabel : "Retry"}
          onReload={onReload}
          onReference={navigate}
          showRelated={false}
          showRemasterNotice={false}
        />
        <RecordDetailPane
          detail={right.data}
          loading={right.isLoading || right.isFetching}
          error={right.error}
          onRetry={
            isArtifactGenerationChanged(right.error)
              ? onReload
              : () => void right.refetch()
          }
          retryLabel={isArtifactGenerationChanged(right.error) ? reloadLabel : "Retry"}
          onReload={onReload}
          onReference={navigate}
          showRelated={false}
          showRemasterNotice={false}
        />
      </div>
    </Modal>
  );
}
