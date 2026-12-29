import { useRouter } from "@tanstack/react-router";
import { referenceRecordTarget } from "./recordReferenceDestination";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { referenceQueryMeta } from "../queries/referenceQueries";
import { EvidencePagination } from "./EvidencePagination";
import { ErrorNotice } from "../feedback/ErrorNotice";
import {
  destinationHref,
  isPrimaryActivation,
  navigateDestination,
} from "../../app/navigation";
import { recordDestination } from "../../app/destinations";
import { Button, Space, Typography } from "antd";
import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { AtlasApiError, getRelationshipOccurrences } from "../../api/atlasApi";
import type {
  RecordNavigationView,
  RelationshipClauseSummaryView,
  RelationshipEvidenceView,
  RelationshipOccurrencesPage,
} from "../../generated/atlas";
import { recordReadingIdentity } from "./useRetainedRecord";
import { isArtifactGenerationChanged } from "../queries/referenceQueries";
export function RelationshipEvidence({
  evidence,
  filter,
  summary,
  resultKey,
  generation,
  onRefresh,
  onNavigate,
}: {
  evidence: RelationshipEvidenceView;
  filter: import("../../generated/atlas").QueryPredicate;
  summary: RelationshipClauseSummaryView;
  resultKey: string;
  generation: string;
  onRefresh?: () => Promise<void>;
  onNavigate?: (selection: RecordNavigationView, anchor: HTMLElement) => void;
}) {
  return (
    <EvidencePage
      key={JSON.stringify([
        generation,
        filter,
        summary.clause_id,
        summary.relationship,
        resultKey,
      ])}
      evidence={evidence}
      filter={filter}
      summary={summary}
      resultKey={resultKey}
      generation={generation}
      onRefresh={onRefresh}
      onNavigate={onNavigate}
    />
  );
}
function EvidencePage({
  evidence,
  filter,
  summary,
  resultKey,
  generation,
  onRefresh,
  onNavigate,
}: Parameters<typeof RelationshipEvidence>[0]) {
  const [page, setPage] = useState(1);
  const [previous, setPrevious] = useState(evidence);
  const query = useQuery<RelationshipOccurrencesPage>({
    meta: referenceQueryMeta,
    queryKey: [
      "relationship-occurrences",
      generation,
      filter,
      summary.clause_id,
      summary.relationship,
      resultKey,
      page,
      evidence.page.size,
    ],
    enabled: page !== 1,
    staleTime: Infinity,
    queryFn: async ({ signal }) => {
      const response = await getRelationshipOccurrences(
        {
          filter,
          clause_id: summary.clause_id,
          result_record_key: resultKey,
          page: { number: page, size: evidence.page.size },
          expected_artifact_generation: generation,
        },
        signal,
      );
      signal.throwIfAborted();
      if (response.artifact_generation !== generation)
        throw new AtlasApiError(409, "Reference collection changed", {
          code: "artifact_generation_changed",
          message: "Reference collection changed",
          recoverable_action: "refresh_results",
        });
      const actual = response.clause.relationship;
      const expected = summary.relationship;
      if (
        response.result_record.record_key !== resultKey ||
        response.clause.clause_id !== summary.clause_id ||
        actual.direction !== expected.direction ||
        actual.include_contents !== expected.include_contents ||
        recordReadingIdentity(actual.selection.record_key, actual.selection) !==
          recordReadingIdentity(expected.selection.record_key, expected.selection)
      )
        throw new Error("Unable to verify reference links response");
      return response;
    },
  });
  const changed = isArtifactGenerationChanged(query.error);
  const displayed = page === 1 ? evidence : (query.data ?? previous);
  return (
    <div className="relationship-evidence__body" aria-busy={query.isFetching}>
      {query.error && (
        <ErrorNotice
          error={query.error}
          title="Unable to update links"
          description="Previously loaded links remain below."
          action={
            <Button
              size="small"
              onClick={() => (changed ? void onRefresh?.() : void query.refetch())}
              disabled={changed && !onRefresh}
            >
              {changed ? "Refresh results" : "Retry"}
            </Button>
          }
        />
      )}
      <ul className="relationship-evidence__list">
        {displayed.occurrences.map((occurrence, index) => {
          const target = referenceRecordTarget(occurrence.destination);
          return (
            <li key={JSON.stringify([occurrence.source, occurrence.ordinal, index])}>
              <Space wrap>
                <EvidenceLink
                  selection={occurrence.source_navigation}
                  title={occurrence.source_title ?? "Referring record"}
                  onNavigate={onNavigate}
                />
                <Typography.Text type="secondary">→</Typography.Text>
                {target ? (
                  <EvidenceLink
                    selection={target}
                    title={occurrence.target_title ?? "Referenced record"}
                    onNavigate={onNavigate}
                  />
                ) : (
                  <Typography.Text type="secondary">
                    Reference unavailable
                  </Typography.Text>
                )}
              </Space>
            </li>
          );
        })}
      </ul>
      {evidence.page.total > evidence.page.size && (
        <EvidencePagination
          page={displayed.page}
          label="links"
          loading={query.isFetching}
          disabled={query.isError}
          onChange={(next) => {
            setPrevious({
              clause_id: evidence.clause_id,
              occurrences: displayed.occurrences,
              page: displayed.page,
            });
            setPage(next);
          }}
        />
      )}
      <Typography.Text type="secondary">
        {displayed.occurrences.length} of {displayed.page.total.toString()} links
      </Typography.Text>
    </div>
  );
}
function EvidenceLink({
  selection,
  title,
  onNavigate,
}: {
  selection: RecordNavigationView;
  title: string;
  onNavigate?: (selection: RecordNavigationView, anchor: HTMLElement) => void;
}) {
  const atlasRouter = useRouter();
  const reference = useReferenceRecordNavigation();
  const route = recordDestination({
    recordKey: selection.record_key,
    selection,
  });
  return (
    <Typography.Link
      href={destinationHref(route, atlasRouter)}
      onClick={(event) => {
        if (!isPrimaryActivation(event)) return;
        event.preventDefault();
        if (onNavigate) onNavigate(selection, event.currentTarget);
        else if (reference)
          reference(selection.record_key, event.currentTarget, selection);
        else navigateDestination(route, undefined, atlasRouter);
      }}
    >
      {title}
    </Typography.Link>
  );
}
