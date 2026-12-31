import {
  DEFAULT_SEARCH_PREFERENCES,
  LEGACY_SEARCH_PROFILE_KEY,
  SEARCH_PREFERENCES_KEY,
  readSearchPreferences,
  effectiveMatchDisplay,
  writeSearchPreferences,
} from "./searchPreferences";

beforeEach(() => localStorage.clear());

it("uses record Similar defaults", () => {
  const preferences = readSearchPreferences();
  expect(effectiveMatchDisplay(preferences.matchDisplay, true)).toBe("sections");
  expect(effectiveMatchDisplay(preferences.matchDisplay, false)).toBe("hidden");
  expect(preferences).toEqual({
    version: 1,
    model: null,
    ranking: "score",
    searchContent: "all",
    sourceSectionsByFamily: {},
    matchDisplay: null,
    showSmallerWeights: false,
    recordSimilarity: { method: "passages", decay: 0.5, candidateParts: "any" },
  });
});

it("ignores retired trait preferences while retaining record preferences", () => {
  const preferences = {
    ...DEFAULT_SEARCH_PREFERENCES,
    traitSimilarity: {
      method: "passages" as const,
      decay: 0.75,
      candidateParts: "any" as const,
    },
  };
  localStorage.setItem(
    SEARCH_PREFERENCES_KEY,
    JSON.stringify({
      ...preferences,
      sourceSectionsByFamily: { trait: "core", npc: "core" },
    }),
  );
  expect(readSearchPreferences()).toEqual({
    ...DEFAULT_SEARCH_PREFERENCES,
    sourceSectionsByFamily: { npc: "core" },
  });
});

it("remembers general preferences across browser-owner launches", () => {
  const preferences = {
    ...DEFAULT_SEARCH_PREFERENCES,
    model: "embeddinggemma",
    ranking: "rrf" as const,
    matchDisplay: "detailed" as const,
    showSmallerWeights: true,
    recordSimilarity: {
      method: "content-average" as const,
      decay: 0.75,
      candidateParts: "corresponding" as const,
    },
  };
  expect(writeSearchPreferences(preferences)).toBe(true);
  expect(readSearchPreferences()).toEqual(preferences);
});

it("migrates the existing model preference without losing its choice", () => {
  localStorage.setItem(LEGACY_SEARCH_PROFILE_KEY, "embeddinggemma");
  expect(readSearchPreferences().model).toBe("embeddinggemma");
  expect(JSON.parse(localStorage.getItem(SEARCH_PREFERENCES_KEY)!)).toMatchObject({
    version: 1,
    model: "embeddinggemma",
  });
  expect(localStorage.getItem(LEGACY_SEARCH_PROFILE_KEY)).toBeNull();
});

it("does not erase the legacy preference if migration cannot be persisted", () => {
  localStorage.setItem(LEGACY_SEARCH_PROFILE_KEY, "embeddinggemma");
  const write = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
    throw new Error("blocked");
  });
  try {
    expect(readSearchPreferences().model).toBe("embeddinggemma");
    expect(localStorage.getItem(LEGACY_SEARCH_PROFILE_KEY)).toBe("embeddinggemma");
  } finally {
    write.mockRestore();
  }
});

it("recovers malformed optional preferences without accepting invalid decay", () => {
  localStorage.setItem(
    SEARCH_PREFERENCES_KEY,
    JSON.stringify({
      version: 1,
      model: "bge-base",
      ranking: "unknown",
      recordSimilarity: {
        method: "content-average",
        decay: -1,
        candidateParts: "corresponding",
      },
      traitSimilarity: {
        method: "baseline",
        decay: 1,
        candidateParts: "corresponding",
      },
    }),
  );
  expect(readSearchPreferences()).toEqual({
    ...DEFAULT_SEARCH_PREFERENCES,
    model: "bge-base",
    recordSimilarity: {
      method: "content-average",
      decay: 0.5,
      candidateParts: "corresponding",
    },
  });

  localStorage.setItem(
    SEARCH_PREFERENCES_KEY,
    JSON.stringify({
      version: 1,
      recordSimilarity: { method: "baseline", decay: 0.75, candidateParts: "unknown" },
    }),
  );
  expect(readSearchPreferences().recordSimilarity).toEqual({
    method: "baseline",
    decay: 0.75,
    candidateParts: "any",
  });
});

it("uses defaults when storage cannot be read", () => {
  const read = vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
    throw new Error("blocked");
  });
  try {
    expect(readSearchPreferences()).toEqual(DEFAULT_SEARCH_PREFERENCES);
  } finally {
    read.mockRestore();
  }
});

it("extends existing browser preferences with independent content and family presets", () => {
  const previous = {
    version: 1,
    model: "embeddinggemma",
    ranking: "rrf",
    showSimilarityDetails: true,
    showSmallerWeights: true,
    searchContent: "core",
    sourceSectionsByFamily: { npc: "core", hazard: "all", equipment: "custom" },
    recordSimilarity: {
      method: "passages",
      decay: 0.85,
      candidateParts: "corresponding",
    },
  };
  localStorage.setItem(SEARCH_PREFERENCES_KEY, JSON.stringify(previous));
  const preferences = readSearchPreferences();
  expect(preferences).toMatchObject({
    model: "embeddinggemma",
    ranking: "rrf",
    matchDisplay: "detailed" as const,
    showSmallerWeights: true,
    searchContent: "core",
    sourceSectionsByFamily: { npc: "core", hazard: "all" },
    recordSimilarity: previous.recordSimilarity,
  });
  expect(preferences.sourceSectionsByFamily).not.toHaveProperty("equipment");
  expect(writeSearchPreferences(preferences)).toBe(true);
  expect(readSearchPreferences()).toEqual(preferences);
});

it.each(["hidden", "sections", "detailed"] as const)(
  "remembers the %s match display independently of legacy details",
  (matchDisplay) => {
    localStorage.setItem(
      SEARCH_PREFERENCES_KEY,
      JSON.stringify({ version: 1, matchDisplay, showSimilarityDetails: true }),
    );
    const preferences = readSearchPreferences();
    expect(preferences.matchDisplay).toBe(matchDisplay);
    expect(writeSearchPreferences(preferences)).toBe(true);
    expect(readSearchPreferences().matchDisplay).toBe(matchDisplay);
    expect(
      JSON.parse(localStorage.getItem(SEARCH_PREFERENCES_KEY)!),
    ).not.toHaveProperty("showSimilarityDetails");
  },
);
it.each([
  [true, "detailed"],
  [false, "hidden"],
  [undefined, null],
])("migrates legacy details %s to %s", (legacy, expected) => {
  localStorage.setItem(
    SEARCH_PREFERENCES_KEY,
    JSON.stringify({
      version: 1,
      showSimilarityDetails: legacy,
      model: "embeddinggemma",
      ranking: "rrf",
    }),
  );
  expect(readSearchPreferences()).toMatchObject({
    matchDisplay: expected,
    showSmallerWeights: false,
    model: "embeddinggemma",
    ranking: "rrf",
  });
});
it("recovers an invalid display preference without accepting arbitrary values", () => {
  localStorage.setItem(
    SEARCH_PREFERENCES_KEY,
    JSON.stringify({ version: 1, matchDisplay: "invalid" }),
  );
  expect(readSearchPreferences().matchDisplay).toBeNull();
});
