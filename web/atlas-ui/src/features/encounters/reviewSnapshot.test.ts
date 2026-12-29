import { QueryClient } from "@tanstack/react-query";
import { AtlasApiError } from "../../api/apiError";
import { encounterKeys } from "../../shared/queries/savedQueries";
import { readEncounterReview } from "./reviewSnapshot";

it.each([
  [3, "g2", true],
  [2, "g2", false],
  [3, "g1", false],
  [3, null, false],
  [3, undefined, true],
] as const)(
  "binds a stale decision to its opening revision %s and generation %s",
  async (revision, generation, invalidates) => {
    const client = new QueryClient();
    const key = encounterKeys.detail("owner");
    client.setQueryData(key, { revision: 3, artifact_generation: "g2" });
    const error = new AtlasApiError(409, "changed", {
      code: "artifact_generation_changed",
      message: "changed",
    });
    await expect(
      readEncounterReview(client, "owner", revision, generation, () =>
        Promise.reject(error),
      ),
    ).rejects.toBe(error);
    expect(client.getQueryState(key)?.isInvalidated).toBe(invalidates);
  },
);
it("leaves the current roster usable when the optional review fails", async () => {
  const client = new QueryClient();
  const key = encounterKeys.detail("owner");
  client.setQueryData(key, { revision: 3, artifact_generation: null });
  const error = new Error("offline");
  await expect(
    readEncounterReview(client, "owner", 3, null, () => Promise.reject(error)),
  ).rejects.toBe(error);
  expect(client.getQueryState(key)?.isInvalidated).toBe(false);
});
