import { queryOptions } from "@tanstack/react-query";
import { Button } from "antd";
import { AtlasApiError, getProgression } from "../../api/atlasApi";
import type { ProgressionRequest, RecordNavigationView } from "../../generated/atlas";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { ProgressionGraphRepairError } from "./progressionGraphRepairError";
import {
  isArtifactGenerationChanged,
  referenceQueryMeta,
} from "../queries/referenceQueries";

export async function loadProgression(
  request: ProgressionRequest,
  signal: AbortSignal,
) {
  const result = await getProgression(request, signal);
  if (result.artifact_generation !== request.artifact_generation) {
    throw new AtlasApiError(409, "Reference data changed", {
      code: "artifact_generation_changed",
      message: "Reference data changed.",
    });
  }
  if (result.selection.record_key !== request.selection.record_key) {
    throw new AtlasApiError(200, "Invalid progression response");
  }
  return result;
}

export function progressionQuery(
  selection: RecordNavigationView,
  generation: string,
  offset?: number,
) {
  return queryOptions({
    meta: referenceQueryMeta,
    queryKey:
      offset == null
        ? ["progression", generation, selection, "overview"]
        : ["progression", generation, selection, "required_by", offset],
    queryFn: ({ signal }) =>
      loadProgression(
        {
          selection,
          artifact_generation: generation,
          ...(offset == null ? {} : { direction: "required_by", offset }),
        },
        signal,
      ),
    staleTime: Infinity,
    retry: false,
  });
}

export function ProgressionError({
  error,
  retry,
  onReload,
  reloadLabel = "Reload record",
}: {
  error: unknown;
  retry?: () => void;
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
      title="Unable to load progression"
      description={
        import.meta.env.DEV && error instanceof ProgressionGraphRepairError
          ? error.reason === "unavailable"
            ? "Connector repair is unavailable. Retry or switch to List."
            : "These connectors need more clearance. Retry or switch to List."
          : undefined
      }
      action={
        (reload ? onReload : retry) && (
          <Button size="small" onClick={reload ? onReload : retry}>
            {reload ? reloadLabel : "Retry"}
          </Button>
        )
      }
    />
  );
}
