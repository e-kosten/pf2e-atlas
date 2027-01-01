import type { ReactNode } from "react";
import { Button } from "antd";
import { keepPreviousData, useInfiniteQuery } from "@tanstack/react-query";
import type { SpellPath } from "./SpellProgression";
import type { SpellDependentView } from "../../generated/atlas";
import {
  boundReferenceMeta,
  isArtifactGenerationChanged,
} from "../queries/referenceQueries";
import { LoadingStatus } from "../ui/LoadingStatus";
import { readSubject, invalidProgressionResponse } from "./recordExploreQueries";
import { ListLink, RequirementLink, Qualifications } from "./ProgressionListLinks";
import { alsoRequires, flatPrerequisites } from "./progressionRequirements";
import { RequirementProse } from "./ProgressionListReference";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { ReadRecord } from "./ProgressionRelationship";
import { ProgressionListHeading, ProgressionListCount } from "./ProgressionListLayout";
import { useCompleteList } from "./progressionListReads";

type Source = {
  scope: SpellPath | Omit<SpellPath, "visit_scope">;
  label: string;
  previousLabel?: string;
  control?: ReactNode;
};

function useSpellPaths({ scope, label, previousLabel }: Source) {
  const scoped = "visit_scope" in scope;
  const queryKey = [scoped ? "spell-paths" : "tradition-spell-paths", scope];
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
        scoped
          ? {
              kind: "spell_paths",
              offset: pageParam,
              list_order: true,
            }
          : { kind: "tradition_spell_paths", offset: pageParam },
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
      return { ...result, label, previousLabel };
    },
    getNextPageParam: (page) => page.options.next_offset ?? undefined,
  });

  // Keep the offer, header action and other sections available during this
  // independent read. Only continuations need the List queue.
  useCompleteList(queryKey, query, !!query.data);
  return query;
}

function targetsByRequirement(targets: SpellDependentView[]) {
  const groups = new Map<string, SpellDependentView[]>();
  for (const target of targets) {
    // Source locations identify the owning feat, not a different clause.
    const key = JSON.stringify(
      [target.casting_path, target.requirements],
      (field, value) => (field === "source_location" ? undefined : value),
    );
    const group = groups.get(key) ?? [];
    group.push(target);
    groups.set(key, group);
  }
  return Array.from(groups.values());
}

function primaryCondition(target: SpellDependentView) {
  return flatPrerequisites(target.requirements)?.find(
    (item) => item.path === target.casting_path,
  );
}

function Conditions({
  target,
  shared,
}: {
  target: SpellDependentView;
  shared: boolean;
}) {
  const primary = primaryCondition(target);
  const rest = primary && alsoRequires(target.requirements, target.casting_path);
  if (!primary || !rest)
    return <RequirementProse label="Prerequisites" entries={target.requirements} />;
  return (
    <>
      {!shared && (
        <div className="record-progression__note">
          <RequirementLink item={primary} />
        </div>
      )}
      {rest.length > 0 && <RequirementProse label="Also requires" entries={rest} />}
    </>
  );
}

export function SpellPrerequisites(props: Source) {
  const query = useSpellPaths(props);
  const pages = isArtifactGenerationChanged(query.error)
    ? undefined
    : query.data?.pages;
  const first = pages?.[0],
    previous = query.isPlaceholderData;
  const pending = query.isPending || previous || query.isFetchingNextPage;
  const tradition = !("visit_scope" in props.scope);
  const title = "Spells used in prerequisites";
  if (!props.control && !first?.total && !pending && !query.error) return null;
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
      {!tradition && (first || pending || props.control) && (
        <div className="spell-paths-heading">
          <h4>
            <span aria-hidden={previous}>
              {title}
              {first ? " · " + first.total : ""}
            </span>
            {previous && first && (
              <span className="spell-previous" title={first.label}>
                Previous · {first.previousLabel ?? first.label}
              </span>
            )}
          </h4>
          {pending && (
            <LoadingStatus
              key={JSON.stringify(props.scope)}
              label="Checking spell prerequisites…"
              showLabel={false}
            />
          )}
          {props.control}
        </div>
      )}
      {first && first.total > 0 && (
        <div className="spell-paths" inert={previous} aria-busy={previous}>
          {pages?.flatMap((page) =>
            page.options.entries.map((entry) => {
              const id = entry.navigation.record_key,
                rank = page.ranks[id],
                link = entry.actions?.[0];
              const targets = page.targets[id];
              const primary = primaryCondition(targets[0]);
              const shared =
                !!primary &&
                targets.every(
                  (target) =>
                    primaryCondition(target)?.subject_key === primary.subject_key,
                );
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
                    {shared && (
                      <div className="record-progression__note spell-condition">
                        <RequirementLink item={primary} />
                      </div>
                    )}
                    <Qualifications notes={entry.qualifications} />
                  </div>
                  <div>
                    {targetsByRequirement(targets).map((group) => (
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
                        <Conditions target={group[0]} shared={shared} />
                      </div>
                    ))}
                  </div>
                </div>
              );
            }),
          )}
        </div>
      )}
      {pending && tradition && (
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
