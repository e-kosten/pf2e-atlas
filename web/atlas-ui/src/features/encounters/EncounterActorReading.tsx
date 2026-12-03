import { useDesktopTab } from "../../app/DesktopTabContext";
import { useReferenceQueryRetirement } from "../../shared/queries/useReferenceQueryRetirement";
import { referenceQueryMeta } from "../../shared/queries/referenceQueries";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import type { ComponentProps } from "react";
import { Button, Spin } from "antd";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  EncounterContentCurrent,
  isEncounterReadingStale,
  readEmbeddedContent,
} from "../../shared/records/encounterReading";
import { RecordPresentation } from "../../shared/records/RecordPresentation";
import { isArtifactGenerationChanged } from "../../shared/queries/referenceQueries";
import { useRetainedRecord } from "../../shared/records/useRetainedRecord";

/** Read authored text separately; never replace effective encounter facts. */
export function EncounterActorReading(
  props: ComponentProps<typeof RecordPresentation>,
) {
  const { reading, presentation, relationships = [] } = props;
  const tab = useDesktopTab();
  const client = useQueryClient();
  const identity = JSON.stringify([
    reading?.parent,
    reading?.generation,
    reading?.encounter?.encounterRef,
    reading?.encounter?.participantKey,
    "actor_content",
  ]);
  const queryKey = ["embedded-reading", identity, reading?.encounter?.revision];
  const enabled =
    Boolean(reading) &&
    (presentation.body.kind === "creature" || presentation.body.kind === "hazard");
  const query = useQuery({
    meta: referenceQueryMeta,
    queryKey,
    enabled,
    queryFn: ({ signal }) =>
      readEmbeddedContent(
        {
          parent: { record_key: reading!.parent.record_key },
          artifact_generation: reading!.generation,
          selection: { kind: "actor_content" },
        },
        signal,
        reading?.encounter,
      ),
    staleTime: Infinity,
    retry: false,
    refetchOnWindowFocus: false,
  });
  const retirement = useReferenceQueryRetirement(queryKey);
  const data = useRetainedRecord(
    JSON.stringify([identity, retirement]),
    query.data,
    query.error,
  );
  const entry = enabled ? data?.entries[0] : undefined;
  const changed =
    isArtifactGenerationChanged(query.error) || isEncounterReadingStale(query.error);
  const reloadParent = () => {
    if (reading?.reloadParent) reading.reloadParent();
    else if (tab) {
      void client.invalidateQueries({
        predicate: ({ queryKey }) =>
          queryKey[0] === "encounter" || queryKey[0] === "encounter-route",
      });
    } else window.location.reload();
  };
  return (
    <div className="encounter-actor-reading">
      {enabled && query.isFetching && (
        <div className="detail-refresh" aria-label="Loading rules text">
          <Spin size="small" delay={500} />
        </div>
      )}
      {enabled && query.isError && (
        <ErrorNotice
          error={query.error}
          compact
          className="encounter-actor-reading__status"
          title={
            changed
              ? "Reference changed. Reload the encounter."
              : entry
                ? "Could not update rules text. Previous text shown."
                : "Rules text unavailable."
          }
          action={
            <Button
              size="small"
              onClick={() => (changed ? reloadParent() : void query.refetch())}
            >
              {changed ? "Reload encounter" : "Retry"}
            </Button>
          }
        />
      )}
      <EncounterContentCurrent
        value={!query.isError && entry === query.data?.entries[0]}
      >
        <RecordPresentation
          {...props}
          reading={
            reading
              ? { ...reading, reloadParent, reloadParentLabel: "Reload encounter" }
              : undefined
          }
          presentation={
            entry ? { ...presentation, content: entry.content } : presentation
          }
          relationships={
            entry ? [...relationships, ...entry.relationships] : relationships
          }
        />
      </EncounterContentCurrent>
    </div>
  );
}
