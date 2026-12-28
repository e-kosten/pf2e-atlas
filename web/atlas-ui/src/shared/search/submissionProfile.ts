import type { WorkspaceSearchDefault } from "./SearchProfileContext";
import type { useReferenceGeneration } from "./useReferenceGeneration";

/** Wait for both the model and any URL commit before accepting this submission.
 * An unavailable default permits keyword fallback. A rejected generation does not. */
export async function resolveSubmissionProfile(
  resolve: (() => Promise<WorkspaceSearchDefault | undefined>) | undefined,
  owner: Pick<ReturnType<typeof useReferenceGeneration>, "acceptsWorkspaceGeneration">,
  isCurrent: () => boolean,
  commit?: () => Promise<void>,
) {
  const [profile] = await Promise.all([resolve?.(), commit?.()]);
  if (!isCurrent()) return { kind: "stale" as const };
  if (!profile) return { kind: "unavailable" as const };
  if (!owner.acceptsWorkspaceGeneration(profile.generation))
    return { kind: "rejected" as const };
  return { kind: "resolved" as const, profile };
}
