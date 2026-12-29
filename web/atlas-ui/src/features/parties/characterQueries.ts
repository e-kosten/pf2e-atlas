import {
  characterKeys,
  requireFreshRead,
  invalidateSavedReads,
  restartEncounterRoutes,
} from "../../shared/queries/savedQueries";
import { useReferenceQueryRetirement } from "../../shared/queries/useReferenceQueryRetirement";
import {
  useMutation,
  useQuery,
  useQueryClient,
  type QueryClient,
  type Query,
} from "@tanstack/react-query";
import { getCharacter, getCharacters, savePcAbilityLink } from "../../api/atlasApi";
import type { PcReferenceView } from "../../generated/atlas";
import type { AbilityLinkChange } from "./CharacterRuleLinksModal";
import { referenceQueryMeta } from "../../shared/queries/referenceQueries";

export function useCharacters(enabled = true) {
  return useQuery({ ...characterDirectoryQuery(), enabled });
}

function characterDirectoryQuery() {
  return {
    queryKey: characterKeys.directory,
    queryFn: ({ signal }: { signal: AbortSignal }) => getCharacters(signal),
  };
}

export function reviewCharacterDirectory(client: QueryClient) {
  void client.cancelQueries({ queryKey: characterKeys.directory, exact: true });
  return requireFreshRead(client, characterKeys.directory, () =>
    client.fetchQuery({
      ...characterDirectoryQuery(),
      staleTime: 0,
      retry: false,
    }),
  );
}

export function useCharacter(characterKey: string) {
  const queryKey = characterKeys.detail(characterKey);
  const query = useQuery({
    queryKey,
    queryFn: async ({ signal, client }) => {
      const next = await getCharacter(characterKey, signal);
      signal.throwIfAborted();
      const current = client.getQueryData<PcReferenceView>(queryKey);
      return next && current && current.character_revision > next.character_revision
        ? current
        : next;
    },
    meta: referenceQueryMeta,
  });
  useReferenceQueryRetirement(queryKey);
  return query;
}

export function refreshCharacters(
  client: QueryClient,
  key?: string,
  saved?: PcReferenceView,
  encounterKey?: string,
) {
  const affected = ({ queryKey: [kind, ref, target], state }: Query) => {
    if (kind === "characters" || kind === "parties" || kind === "encounters")
      return true;
    if (kind === "character") return !key || ref === key;
    if (kind === "pc-reference") {
      const pc = state.data as PcReferenceView | undefined;
      return (
        !pc ||
        !key ||
        pc.character_key === key ||
        (encounterKey && target === encounterKey) === true
      );
    }
    // Encounter projections don't expose their underlying character keys.
    // Include unresolved identities and refresh the roster when a PC can be affected.
    if (kind === "encounter" || kind === "encounter-add-difficulty")
      return !encounterKey || ref === encounterKey;
    return false;
  };
  const refresh = invalidateSavedReads(client, affected, () => {
    if (!saved) return;
    client.setQueriesData<PcReferenceView>(
      {
        predicate: (query) =>
          affected(query) &&
          (query.queryKey[0] === "pc-reference" || query.queryKey[0] === "character"),
      },
      (current) =>
        current &&
        current.character_key === saved.character_key &&
        current.character_revision <= saved.character_revision
          ? saved
          : current,
    );
    client.setQueryData<PcReferenceView>(
      characterKeys.detail(saved.character_key),
      (current) =>
        current && current.character_revision > saved.character_revision
          ? current
          : saved,
    );
  });
  restartEncounterRoutes(client);
  return refresh;
}

export function useSavedAbilityLink(character: PcReferenceView | null | undefined) {
  const client = useQueryClient();
  return useMutation({
    retry: false,
    mutationFn: ({ abilityKey, selection }: AbilityLinkChange) => {
      if (!character) throw new Error("Character is unavailable.");
      return savePcAbilityLink(character.character_key, abilityKey, {
        expected_character_revision: character.character_revision,
        selection,
      });
    },
    onSuccess: (saved) => refreshCharacters(client, saved.character_key, saved),
    onError: () => void refreshCharacters(client, character?.character_key),
  });
}
