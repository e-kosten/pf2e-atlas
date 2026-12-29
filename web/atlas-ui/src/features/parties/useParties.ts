import { useQuery, type QueryClient } from "@tanstack/react-query";
import { invalidateSavedReads } from "../../shared/queries/savedQueries";
import { getParties, getParty } from "../../api/atlasApi";
import type { PartyDirectoryView, PartyView } from "../../generated/atlas";

export function useParties(enabled = true) {
  return useQuery({
    queryKey: ["parties"],
    queryFn: ({ signal }) => getParties(signal),
    enabled,
    retry: false,
  });
}

export function useParty(key: string, enabled: boolean) {
  return useQuery({
    queryKey: ["parties", "roster", key],
    queryFn: ({ signal }) => getParty(key, signal),
    enabled,
    retry: false,
  });
}

export async function cacheParty(client: QueryClient, saved: PartyView) {
  const queryKey = ["parties"];
  const rosterKey = ["parties", "roster", saved.party_key];
  return invalidateSavedReads(
    client,
    ({ queryKey: [kind, scope, key] }) =>
      kind === "parties" &&
      (scope === undefined ||
        scope === "rosters" ||
        (scope === "roster" && key === saved.party_key)),
    () => {
      client.setQueryData<PartyView>(rosterKey, (current) => {
        if (!current || current.revision > saved.revision) return current ?? saved;
        // A character can change without advancing the party revision.
        const members = new Map(current.members.map((m) => [m.character_key, m]));
        return {
          ...saved,
          members: saved.members.map((member) => {
            const known = members.get(member.character_key);
            return known && known.character_revision > member.character_revision
              ? known
              : member;
          }),
        };
      });
      client.setQueryData<PartyDirectoryView>(
        queryKey,
        (index) =>
          index && {
            ...index,
            parties: index.parties.map((party) =>
              party.party_key === saved.party_key && party.revision <= saved.revision
                ? {
                    party_key: saved.party_key,
                    name: saved.name,
                    revision: saved.revision,
                    member_count: saved.members.length,
                  }
                : party,
            ),
          },
      );
    },
  );
}
