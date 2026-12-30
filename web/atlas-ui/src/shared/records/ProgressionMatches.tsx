import { useEffect, useMemo, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, Flex } from "antd";
import type { QueryPredicate, ProgressionMatchesView } from "../../generated/atlas";
import { ErrorNotice } from "../feedback/ErrorNotice";
import {
  boundReferenceMeta,
  isArtifactGenerationChanged,
  useRejectedReferenceGeneration,
} from "../queries/referenceQueries";
import { EvidencePagination } from "./EvidencePagination";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { progressionQuery } from "./recordExploreQueries";
import { useRecordReadingVisit } from "./recordExploreLocation";

type Props = {
  first: ProgressionMatchesView;
  filter: QueryPredicate;
  generation: string;
  resultKey: string;
  onRefresh?: () => Promise<void>;
};

export function ProgressionMatches(props: Props) {
  const { first } = props;
  const rejected = useRejectedReferenceGeneration(props.generation);
  if (rejected) return <StaleMatches error={rejected} onRefresh={props.onRefresh} />;
  return first.page.has_more ? (
    <PagedMatches {...props} />
  ) : (
    <Paths actions={first.actions} generation={props.generation} />
  );
}

function StaleMatches({
  error,
  onRefresh,
}: {
  error: unknown;
  onRefresh?: Props["onRefresh"];
}) {
  return (
    <ErrorNotice
      error={error}
      title="Progression matches have changed"
      description="Refresh results to see current paths."
      action={
        onRefresh && (
          <Button size="small" onClick={() => void onRefresh()}>
            Refresh results
          </Button>
        )
      }
    />
  );
}

function PagedMatches({ first, filter, generation, resultKey, onRefresh }: Props) {
  const visit = useRecordReadingVisit();
  const client = useQueryClient();
  // Restore the page containing the original link before the reader focuses it on Back.
  const key = useMemo(
    () => ["progression-matches", visit, generation, resultKey, filter],
    [visit, generation, resultKey, filter],
  );
  const { data: previous } = useQuery({
    queryKey: key,
    meta: boundReferenceMeta(generation),
    enabled: false,
    initialData: first,
  });
  const [requested, request] = useState<number>();
  const number = requested ?? previous.page.number;
  const query = useQuery({
    ...progressionQuery(resultKey, generation, {
      kind: "search_matches",
      filter,
      number,
    }),
    enabled: number !== 1,
  });
  const matches = number === 1 ? first : (query.data?.result ?? previous);
  useEffect(() => {
    if (matches.page.number !== previous.page.number)
      client.setQueryData<ProgressionMatchesView>(key, {
        page: matches.page,
        actions: matches.actions,
      });
  }, [client, key, matches, previous]);
  if (isArtifactGenerationChanged(query.error))
    return <StaleMatches error={query.error} onRefresh={onRefresh} />;
  return (
    <Flex vertical gap="small" aria-busy={query.isFetching}>
      {query.error && (
        <ErrorNotice
          title="Unable to update progression matches"
          description="Previously loaded matches remain below."
          error={query.error}
          action={
            <Button size="small" onClick={() => void query.refetch()}>
              Retry
            </Button>
          }
        />
      )}
      <Paths actions={matches.actions} generation={generation} />
      <EvidencePagination
        label="progression matches"
        page={matches.page}
        loading={query.isFetching}
        disabled={query.isError}
        onChange={request}
      />
    </Flex>
  );
}

function Paths({
  actions,
  generation,
}: Pick<ProgressionMatchesView, "actions"> & { generation: string }) {
  return (
    <ul className="reader-match-context__sections">
      {actions.map((action) => {
        const { provider, contributor, target, decision, role } = action;
        const label =
          action.direction === "outgoing" ? action.provider_label : action.target_label;
        const context = action.contributor_label
          ? label + " with " + action.contributor_label
          : label;
        const spell = action.spell;
        const focused =
          contributor && (role === "offers" || role === "conditional_grants")
            ? ({ provider, contributor, target, decision, role } as const)
            : undefined;
        const direct =
          spell &&
          (role === "grants" || role === "offers" || role === "conditional_grants")
            ? ({
                provider,
                target,
                role,
                decision: "spell/" + generation + "/" + spell.address,
              } as const)
            : undefined;
        const title = !focused
          ? "View spell benefit"
          : role === "offers"
            ? "View choice"
            : "View conditions";
        return (
          <li
            key={JSON.stringify([
              provider,
              contributor,
              target,
              decision,
              role,
              spell?.address,
              action.direction,
            ])}
          >
            <Flex wrap align="baseline" gap="small">
              <span>{context}</span>
              {spell && <span>{spell.label}</span>}
              <ProgressionSubjectLink
                subject={{ kind: "record", record_key: provider }}
                label={action.provider_label}
                accessibleLabel={title + " for " + context}
                focus={focused ?? direct}
              >
                {title}
              </ProgressionSubjectLink>
            </Flex>
            {spell?.notes.map((note) => (
              <div key={note}>{note}</div>
            ))}
          </li>
        );
      })}
    </ul>
  );
}
