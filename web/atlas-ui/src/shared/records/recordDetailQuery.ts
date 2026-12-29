import { queryOptions } from "@tanstack/react-query";
import { AtlasApiError, getRecordDetail } from "../../api/atlasApi";
import { boundReferenceMeta } from "../queries/referenceQueries";
import type {
  RecordDetailRequest,
  RecordDetailView,
  RecordNavigationView,
  RecordSelection,
} from "../../generated/atlas";

export function recordDetailQueryOptions(
  recordKey: string | null,
  selection?: RecordNavigationView,
  generation?: string | null,
  fields?: string[],
  includeSectionRendering = false,
  includeCharacterSheet = false,
  includeSimilarityFamily = false,
) {
  const fullRecord =
    !fields?.length &&
    !selection?.embedded_path.length &&
    !selection?.field &&
    !selection?.passage &&
    selection?.spell_rank === undefined;
  const request =
    recordKey !== null
      ? {
          ...recordDetailRequest(
            {
              embedded_path: [],
              field: null,
              passage: null,
              source_fingerprint: null,
              ...selection,
              record_key: recordKey,
            },
            fields,
            generation,
            includeSectionRendering,
          ),
          ...(fullRecord && includeCharacterSheet
            ? { include_character_sheet: true }
            : {}),
          ...(fullRecord && includeSimilarityFamily
            ? { include_similarity_family: true }
            : {}),
          ...(fullRecord ? { include_build_choices: true } : {}),
        }
      : undefined;
  return queryOptions<RecordDetailView>({
    queryKey: ["record-detail", recordKey, request ?? null],
    meta: boundReferenceMeta(generation),
    ...(selection?.embedded_path[0]?.collection === "/pages"
      ? { staleTime: 10_000 }
      : {}),
    queryFn: async ({ signal }) => {
      if (!request) throw new Error("No record selected");
      const detail = await getRecordDetail(request, signal);
      signal.throwIfAborted();
      if (generation != null && detail.artifact_generation !== generation)
        throw new AtlasApiError(409, "The reference collection changed.", {
          code: "artifact_generation_changed",
          message: "The reference collection changed.",
          recoverable_action: "refresh_results",
        });
      return detail;
    },
    enabled: recordKey !== null,
  });
}

export function recordDetailRequest(
  selection: RecordNavigationView,
  fields?: string[],
  generation?: string | null,
  includeSectionRendering = false,
): RecordDetailRequest {
  const { field, ...address } = selection;
  return {
    ...address,
    ...(includeSectionRendering ? { include_section_rendering: true } : {}),
    fields: fields ?? (field ? [field] : []),
    ...(generation != null ? { expected_artifact_generation: generation } : {}),
  };
}

export function recordSelection(navigation: RecordNavigationView): RecordSelection {
  return {
    address: {
      record_key: navigation.record_key,
      embedded_path: navigation.embedded_path,
      source_fingerprint: navigation.source_fingerprint,
    },
    fields: navigation.field ? [navigation.field] : [],
    passage: navigation.passage,
    spell_rank: navigation.spell_rank,
  };
}
