import {
  useSearchProfile,
  type SearchProfileSelection,
} from "../search/SearchProfileContext";
import {
  hasCoreSourcePreference,
  similarityFromPreferences,
} from "../search/similarityState";

export type RelatedProfile = Pick<
  SearchProfileSelection,
  "id" | "storedVectors" | "preferences"
>;

export function useRelatedFamily(owner?: RelatedProfile) {
  const inherited = useSearchProfile();
  const profile = owner ?? inherited;
  return (
    profile.id !== null &&
    profile.storedVectors &&
    similarityFromPreferences(profile.preferences.recordSimilarity).method !==
      "baseline" &&
    hasCoreSourcePreference(profile.preferences)
  );
}
