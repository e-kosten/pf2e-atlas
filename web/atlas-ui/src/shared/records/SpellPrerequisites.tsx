import { Button } from "antd";
import { keepPreviousData, useInfiniteQuery } from "@tanstack/react-query";
import type { SpellSearchScope, SpellDependentView } from "../../generated/atlas";
import {
  boundReferenceMeta,
  isArtifactGenerationChanged,
} from "../queries/referenceQueries";
import { LoadingStatus } from "../ui/LoadingStatus";
import { readSubject, invalidProgressionResponse } from "./recordExploreQueries";
import { ListLink, RequirementLink, Qualifications } from "./ProgressionListLinks";
import { requirementPhrase } from "./progressionRequirementPresentation";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { ReadRecord } from "./ProgressionRelationship";
import { ProgressionListHeading, ProgressionListCount } from "./ProgressionListLayout";
import { useCompleteList } from "./progressionListReads";

type Source = {
  scope: SpellSearchScope | Omit<SpellSearchScope, "visit_scope">;
  label: string;
};

export function useSpellPaths({ scope, label }: Source, surface: "list" | "graph") {
  const scoped = "visit_scope" in scope;
  const queryKey = [scoped ? "spell-paths" : "tradition-spell-paths", surface, scope];
  const query = useInfiniteQuery({
    queryKey,
    meta: boundReferenceMeta(scope.artifact_generation),
    retry: false,
    placeholderData: keepPreviousData,
    staleTime: Infinity,
    initialPageParam: 0,
    queryFn: async ({ signal, pageParam }) => {
      const { result } = await readSubject(
        scope.key,
        scope.artifact_generation,
        { kind: scoped ? "spell_paths" : "tradition_spell_paths", offset: pageParam },
        signal,
        scoped ? { scope: scope.visit_scope } : undefined,
      );
      if (result.kind !== "spell_paths") throw invalidProgressionResponse();
      const next = result.options.next_offset;
      const entries = result.options.entries;
      if (
        (next != null &&
          (next !== pageParam + entries.length ||
            next <= pageParam ||
            next >= result.total)) ||
        (next == null && pageParam + entries.length !== result.total) ||
        entries.some(
          ({ navigation: { record_key: id } }) =>
            !result.targets[id]?.length || !result.ranks[id],
        )
      )
        throw invalidProgressionResponse();
      return { ...result, label };
    },
    getNextPageParam: (page) => page.options.next_offset ?? undefined,
  });

  // Keep the offer, header action and other sections available during this
  // independent read. Only continuations need the List queue.
  useCompleteList(queryKey, query, surface === "list" && !!query.data);
  return query;
}

function targetsByRequirement(targets: SpellDependentView[]) {
  const groups = new Map<string, SpellDependentView[]>();
  for (const target of targets) {
    // Source locations identify the owning feat, not a different clause.
    const key = JSON.stringify(target.requirements, (field, value) =>
      field === "source_location" ? undefined : value,
    );
    const group = groups.get(key) ?? [];
    group.push(target);
    groups.set(key, group);
  }
  return Array.from(groups.values());
}

export function SpellPrerequisites(props: Source) {
  const query = useSpellPaths(props, "list");
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const first = pages?.[0],
    previous = query.isPlaceholderData;
  const pending = query.isPending || previous || query.isFetchingNextPage;
  const tradition = !("visit_scope" in props.scope);
  const title = "Spells used in prerequisites";
  if (!first?.total && !pending && !query.error) return null;
  return (
    <div className="spell-prerequisites">
      {tradition && (
        <>
          <ProgressionListHeading title={title} sectionKey="spell-prerequisites" />
          {first && (
            <ProgressionListCount
              section="spell-prerequisites"
              count={first.total}
              partial={!!query.hasNextPage}
            />
          )}
        </>
      )}
      {first && first.total > 0 && (
        <div className="spell-paths" inert={previous} aria-busy={previous}>
          {!tradition && (
            <h4 tabIndex={-1}>
              {title} · {first.total}
            </h4>
          )}
          {previous && (
            <div className="spell-key">Previous results · {first.label}</div>
          )}
          {pages?.flatMap((page) =>
            page.options.entries.map((entry) => {
              const id = entry.navigation.record_key,
                rank = page.ranks[id],
                link = entry.actions?.[0];
              return (
                <div className="spell-use" key={entry.id}>
                  <div>
                    <span className="spell-rank">
                      {rank.kind === "cantrip" ? "Cantrip" : "Rank " + rank.rank}
                    </span>{" "}
                    <strong>
                      {link ? (
                        <ListLink link={link}>{entry.title}</ListLink>
                      ) : (
                        <ProgressionSubjectLink
                          subject={{ kind: "record", record_key: id }}
                          label={entry.title}
                        >
                          {entry.title}
                        </ProgressionSubjectLink>
                      )}
                    </strong>{" "}
                    <ReadRecord
                      navigation={entry.navigation}
                      label={"Read " + entry.title}
                    />
                    <Qualifications notes={entry.qualifications} />
                  </div>
                  <div>
                    {targetsByRequirement(page.targets[id]).map((group) => (
                      <div
                        key={group[0].navigation.record_key}
                        className="spell-use-target"
                      >
                        <div className="spell-provider-links">
                          {group.map((target) => (
                            <span key={target.navigation.record_key}>
                              <ProgressionSubjectLink
                                subject={{
                                  kind: "record",
                                  record_key: target.navigation.record_key,
                                }}
                                label={target.title}
                              >
                                {target.title}
                              </ProgressionSubjectLink>{" "}
                              <ReadRecord
                                navigation={target.navigation}
                                label={"Read " + target.title}
                              />
                            </span>
                          ))}
                        </div>
                        <div className="record-progression__note">
                          {requirementPhrase(group[0].requirements, (item) => (
                            <RequirementLink item={item} />
                          ))}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              );
            }),
          )}
        </div>
      )}
      {pending && (
        <LoadingStatus
          key={JSON.stringify(props.scope)}
          label="Checking spell prerequisites…"
        />
      )}
      {query.isError && (
        <div role="alert">
          Spell paths unavailable.{" "}
          <Button
            size="small"
            onClick={() =>
              void (query.isFetchNextPageError
                ? query.fetchNextPage()
                : query.refetch())
            }
          >
            Retry
          </Button>
        </div>
      )}
    </div>
  );
}
