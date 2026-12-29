import { useSearchProfile } from "../search/SearchProfileContext";
import {
  hasCoreSourcePreference,
  similarityFromPreferences,
} from "../search/similarityState";

export function useRelatedFamily() {
  const profile = useSearchProfile();
  return (
    profile.id !== null &&
    profile.storedVectors &&
    similarityFromPreferences(profile.preferences.recordSimilarity).method !==
      "baseline" &&
    hasCoreSourcePreference(profile.preferences)
  );
}
