import {
  CancelledError,
  isCancelledError,
  queryOptions,
  type QueryClient,
} from "@tanstack/react-query";
import { AtlasApiError, getProgression, getRelatedRecords } from "../../api/atlasApi";
import type {
  ProgressionRequest,
  ProgressionView,
  RecordNavigationView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  referenceQueryMeta,
} from "../queries/referenceQueries";

export function progressionSelection(selection: RecordNavigationView) {
  // Progression belongs to the spell record at every displayed rank.
  return { ...selection, spell_rank: undefined };
}

function changedGeneration() {
  return new AtlasApiError(409, "Reference data changed", {
    code: "artifact_generation_changed",
    message: "Reference data changed.",
  });
}

export function progressionNeedsReload(error: unknown) {
  return (
    isArtifactGenerationChanged(error) ||
    (error instanceof AtlasApiError &&
      error.appError?.recoverable_action === "reload_record")
  );
}

export async function loadProgression(
  request: ProgressionRequest,
  signal: AbortSignal,
) {
  const result = await getProgression(request, signal);
  if (result.artifact_generation !== request.artifact_generation)
    throw changedGeneration();
  if (result.selection.record_key !== request.selection.record_key) {
    throw new AtlasApiError(200, "Invalid progression response");
  }
  return result;
}

export function hasProgressionGraph(data: ProgressionView) {
  return data.prerequisites.length > 0 || data.required_by.entries.length > 0;
}

export function progressionQuery(
  selection: RecordNavigationView,
  generation: string,
  { branch = false, offset }: { branch?: boolean; offset?: number } = {},
) {
  const record = progressionSelection(selection);
  const direction = offset != null ? "required_by" : branch ? "branch" : undefined;
  return queryOptions({
    meta: referenceQueryMeta,
    queryKey: ["progression", generation, record, direction ?? "overview", offset],
    queryFn: ({ signal }) =>
      loadProgression(
        {
          selection: record,
          artifact_generation: generation,
          direction,
          offset,
        },
        signal,
      ),
    staleTime: Infinity,
    retry: false,
  });
}

export function relatedRecordQueryOptions(
  selection: RecordNavigationView,
  generation: string,
) {
  return queryOptions({
    meta: referenceQueryMeta,
    queryKey: ["related", selection, generation],
    staleTime: Infinity,
    retryOnMount: false,
    queryFn: ({ signal }) =>
      getRelatedRecords({ selection, artifact_generation: generation }, signal),
  });
}

export async function prepareProgression(
  client: QueryClient,
  selection: RecordNavigationView,
  generation: string,
) {
  const overview = progressionQuery(selection, generation, { branch: true });
  const related = relatedRecordQueryOptions(selection, generation);
  const overviewRequest = client.fetchQuery(overview);
  const relatedRequest = client.fetchQuery(related);
  const cache = client.getQueryCache();
  const queries = [overview.queryKey, related.queryKey].map((queryKey) =>
    cache.find({ queryKey, exact: true }),
  );
  const [result, tabs] = await Promise.allSettled([overviewRequest, relatedRequest]);
  const rejections = [result, tabs].flatMap((entry) =>
    entry.status === "rejected" ? [entry.reason as unknown] : [],
  );
  if (
    rejections.some(isCancelledError) ||
    queries.some((query) => !query || cache.get(query.queryHash) !== query)
  ) {
    throw new CancelledError();
  }
  const reload = rejections.find(progressionNeedsReload);
  if (reload) throw reload;
  if (tabs.status === "fulfilled" && tabs.value.artifact_generation !== generation) {
    throw changedGeneration();
  }
  // Explore already renders ordinary Related errors alongside independent tabs.
  if (result.status === "rejected") throw result.reason;
}
