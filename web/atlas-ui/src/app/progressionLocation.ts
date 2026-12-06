import type {
  ProgressionBrowseCategory,
  ProgressionGraphSubject,
} from "../generated/atlas";
import type { AtlasSearchParams } from "./urlState";

export type ProgressionMode = "list" | "graph";

export type ProgressionResults = { text: string; category: ProgressionBrowseCategory };
export type ProgressionResultsOrigin = { visit: string; results: ProgressionResults };

const browseCategories = [
  "skills",
  "classes",
  "archetypes",
  "ancestries",
  "companions",
] as const;

export function limitProgressionText(value: string): string {
  return Array.from(value).slice(0, 180).join("");
}

export function progressionResults(search: AtlasSearchParams): ProgressionResults {
  return {
    text:
      typeof search.q === "string"
        ? limitProgressionText(search.q.trim()).trimEnd()
        : "",
    category:
      browseCategories.find((category) => category === search.browse) ?? "skills",
  };
}

export function progressionResultsSearch(
  results?: ProgressionResults,
): AtlasSearchParams {
  return {
    ...(results?.text ? { q: results.text } : {}),
    ...(results && results.category !== "skills" ? { browse: results.category } : {}),
  };
}

export type ProgressionLocation =
  | {
      subject?: ProgressionGraphSubject;
      mode?: ProgressionMode;
      results?: ProgressionResults;
      invalid?: false;
    }
  | { invalid: true };

const subjectByteLimit = 4096;
const urlAlphabet = /^[A-Za-z0-9_-]+$/;

function encodeRequirement(key: string) {
  const bytes = new TextEncoder().encode(key);
  return btoa(String.fromCharCode(...bytes))
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");
}

export function progressionSearch(
  subject?: ProgressionGraphSubject,
  mode?: ProgressionMode,
): AtlasSearchParams {
  if (!subject) return {};
  return {
    ...(subject.kind === "record"
      ? { record: subject.record_key }
      : { requirement: encodeRequirement(subject.key) }),
    ...(mode ? { view: mode } : {}),
  };
}

export function progressionLocation(search: AtlasSearchParams): ProgressionLocation {
  const { record, requirement, view } = search;
  if (view !== undefined && view !== "graph" && view !== "list")
    return { invalid: true };
  if (record !== undefined) {
    if (
      requirement !== undefined ||
      typeof record !== "string" ||
      !/^[^:/\s]+:[^:/\s]+$/.test(record)
    )
      return { invalid: true };
    return { subject: { kind: "record", record_key: record }, mode: view };
  }
  if (requirement === undefined) return { results: progressionResults(search) };
  if (
    typeof requirement !== "string" ||
    requirement.length > Math.ceil((subjectByteLimit * 4) / 3) ||
    !urlAlphabet.test(requirement)
  )
    return { invalid: true };
  try {
    const raw = atob(requirement.replace(/-/g, "+").replace(/_/g, "/"));
    if (raw.length > subjectByteLimit) return { invalid: true };
    const key = new TextDecoder("utf-8", { fatal: true }).decode(
      Uint8Array.from(raw, (character) => character.charCodeAt(0)),
    );
    if (encodeRequirement(key) !== requirement) return { invalid: true };
    return { subject: { kind: "requirement", key }, mode: view };
  } catch {
    return { invalid: true };
  }
}
