import { useReferenceQueryRetirement } from "../queries/useReferenceQueryRetirement";
import { recordReadingIdentity, useRetainedRecord } from "./useRetainedRecord";
import { useQuery } from "@tanstack/react-query";
import { recordDetailQueryOptions } from "./recordDetailQuery";

export function useRecordDetail(
  recordKey: string | null,
  selection?: import("../../generated/atlas").RecordNavigationView,
  generation?: string | null,
  fields?: string[],
  includeSectionRendering = false,
  includeCharacterSheet = false,
) {
  const options = recordDetailQueryOptions(
    recordKey,
    selection,
    generation,
    fields,
    includeSectionRendering,
    includeCharacterSheet,
  );
  const query = useQuery(options);
  const retirement = useReferenceQueryRetirement(options.queryKey);
  const data = useRetainedRecord(
    JSON.stringify([
      recordReadingIdentity(recordKey, selection),
      generation,
      fields,
      includeSectionRendering,
      includeCharacterSheet,
      retirement,
    ]),
    query.data,
    query.error,
  );
  return { ...query, data };
}
