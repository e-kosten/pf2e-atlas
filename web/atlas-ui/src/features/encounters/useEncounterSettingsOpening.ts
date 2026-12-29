import { useQueryClient } from "@tanstack/react-query";
import type { EncounterDetailView } from "../../generated/atlas";
import { useSettingsOpening } from "../../shared/ui/overlays/useSettingsOpening";
import { encounterDetailQuery, encounterSettingsQuery } from "./encounterQueries";
import { encounterKeys } from "../../shared/queries/savedQueries";

export function useEncounterSettingsOpening(surface: "runner" | "directory") {
  const client = useQueryClient();
  return useSettingsOpening(async (key, signal) => {
    const latest = await client.fetchQuery({
      ...encounterSettingsQuery(key),
      staleTime: 0,
      retry: false,
    });
    signal.throwIfAborted();
    if (surface === "directory") return latest;
    const current = client.getQueryData<EncounterDetailView>(encounterKeys.detail(key));
    if (current && current.revision >= latest.revision) return current;
    // Settings never stand in for the runner's complete roster.
    const detail = await client.fetchQuery({
      ...encounterDetailQuery(key),
      staleTime: 0,
      retry: false,
    });
    signal.throwIfAborted();
    if (detail.revision < latest.revision)
      throw new Error("Encounter changed while opening settings.");
    return detail;
  });
}
