import {
  createBrowserHistory,
  createMemoryHistory,
  RouterContextProvider,
} from "@tanstack/react-router";
import { createAtlasRouter, type AtlasRouter } from "../../app/router";
import { App, ConfigProvider } from "antd";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { SearchSettings } from "./SearchSettings";
import { SearchProfileContext } from "./SearchProfileContext";
import {
  DEFAULT_SEARCH_PREFERENCES,
  type SearchPreferences,
} from "./searchPreferences";
import { DEFAULT_SEARCH_STATE, type SearchFormState } from "../filters/searchState";
import { readinessFixture } from "../../test/fixtures";
import { similarityPartsFixture } from "../../test/similarityFixtures";

const api = vi.hoisted(() => ({ parts: vi.fn() }));
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getSimilarityParts: api.parts,
}));
vi.mock("./SimilaritySourceDocument", () => ({
  SimilaritySourceDocument: () => <section aria-label="Source document preview" />,
}));

const seed = { kind: "record" as const, record_key: "hazards:brown-mold" };
const search = {
  ...DEFAULT_SEARCH_STATE,
  similarSeed: seed.record_key,
  similarity: { method: "passages", decay: 0.5, candidate_parts: "any", parts: null },
} satisfies SearchFormState;

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  api.parts.mockResolvedValue(similarityPartsFixture("generation-1"));
});

function setup(
  state = search as SearchFormState,
  preferences = DEFAULT_SEARCH_PREFERENCES,
  router: AtlasRouter = createAtlasRouter(
    createMemoryHistory({ initialEntries: ["/search"] }),
  ),
) {
  const apply = vi.fn();
  const remember = vi.fn(
    (_preferences: SearchPreferences, _model?: string | null) => true,
  );
  const settings = (
    <QueryClientProvider
      client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}
    >
      <ConfigProvider theme={{ token: { motion: false } }}>
        <App>
          <SearchProfileContext
            value={{
              id: "bge-base",
              defaultId: "bge-base",
              pendingUrlProfile: null,
              profiles: readinessFixture().search_profiles,
              storedVectors: true,
              usable: true,
              loading: false,
              error: null,
              canResetLink: false,
              resetLink: vi.fn(),
              select: vi.fn(),
              preferences,
              applyPreferences: remember,
            }}
          >
            <SearchSettings
              search={state}
              seed={state.similarSeed ? seed : null}
              seedTitle="Brown Mold"
              generation="generation-1"
              onApply={apply}
            />
          </SearchProfileContext>
        </App>
      </ConfigProvider>
    </QueryClientProvider>
  );
  render(<RouterContextProvider router={router}>{settings}</RouterContextProvider>);
  fireEvent.click(screen.getByRole("button", { name: "Search settings" }));
  return { apply, remember };
}

it("keeps advanced controls optional and preserves section edits when returning to settings", async () => {
  const { apply } = setup();
  expect(screen.getByRole("combobox", { name: "Source sections" })).toBeInTheDocument();
  expect(screen.queryByRole("spinbutton", { name: "Match decay" })).toBeNull();
  expect(screen.queryByRole("combobox", { name: "Match display" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Choose sections" }));
  fireEvent.click(await screen.findByRole("checkbox", { name: "Reset" }));
  fireEvent.click(screen.getByRole("button", { name: "Back to search settings" }));
  expect(screen.getByRole("combobox", { name: "Source sections" })).toBeInTheDocument();
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Choose sections" })).toHaveFocus(),
  );
  fireEvent.click(screen.getByRole("button", { name: "Apply" }));
  expect(apply).toHaveBeenCalledWith(
    expect.objectContaining({
      sourceSections: "custom",
      similarityGeneration: "generation-1",
      similarity: expect.objectContaining({ parts: ["description-b"] }),
    }),
    "bge-base",
  );
});

it("resets only the draft until Apply and preserves other family preferences", async () => {
  const preferences: SearchPreferences = {
    ...DEFAULT_SEARCH_PREFERENCES,
    matchDisplay: "detailed" as const,
    showSmallerWeights: true,
    searchContent: "core",
    sourceSectionsByFamily: { hazard: "core", npc: "core" },
    recordSimilarity: {
      method: "content-average",
      decay: 0.85,
      candidateParts: "corresponding",
    },
  };
  const state: SearchFormState = {
    ...search,
    searchContent: "core",
    sourceSections: "custom",
    similarityGeneration: "generation-1",
    similarity: {
      method: "content-average",
      parts: ["description-b"],
      candidate_parts: "corresponding",
    },
  };
  const { apply, remember } = setup(state, preferences);
  fireEvent.click(screen.getByRole("button", { name: "Reset" }));
  expect(apply).not.toHaveBeenCalled();
  expect(remember).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(remember).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Search settings" }));
  fireEvent.click(screen.getByRole("button", { name: "Reset" }));
  await waitFor(() =>
    expect(screen.getByRole("button", { name: "Apply" })).toBeEnabled(),
  );
  fireEvent.click(screen.getByRole("button", { name: "Apply" }));
  expect(apply).toHaveBeenCalledWith(
    expect.objectContaining({
      searchContent: "all",
      sourceSections: "all",
      similarityGeneration: undefined,
      similarity: {
        method: "passages",
        decay: 0.5,
        candidate_parts: "any",
        parts: null,
      },
    }),
    "bge-base",
  );
  expect(remember).toHaveBeenCalledWith(
    expect.objectContaining({
      matchDisplay: null,
      showSmallerWeights: false,
      sourceSectionsByFamily: { hazard: "all", npc: "core" },
    }),
  );
});

it("resets text fusion without inventing a Similar selection", () => {
  const { apply } = setup({
    ...DEFAULT_SEARCH_STATE,
    query: "fire",
    ranking: "rrf",
    searchContent: "core",
  });
  fireEvent.click(screen.getByRole("button", { name: "Reset" }));
  fireEvent.click(screen.getByRole("button", { name: "Apply" }));
  expect(api.parts).not.toHaveBeenCalled();
  expect(apply).toHaveBeenCalledWith(
    expect.objectContaining({
      query: "fire",
      ranking: "score",
      searchContent: "all",
      similarSeed: null,
    }),
    "bge-base",
  );
});

it.each(["hidden", "sections", "detailed"] as const)(
  "applies %s without rerunning the search",
  async (matchDisplay) => {
    const { apply, remember } = setup(search, {
      ...DEFAULT_SEARCH_PREFERENCES,
      matchDisplay: matchDisplay === "detailed" ? "sections" : "detailed",
    });
    fireEvent.click(screen.getByRole("button", { name: "Explanation details" }));
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Match display" }));
    fireEvent.click(
      screen.getByText(
        { hidden: "Hidden", sections: "Matching sections", detailed: "Detailed" }[
          matchDisplay
        ],
        { exact: true },
      ),
    );
    expect(
      screen.queryByRole("switch", { name: "Show smaller weights" }) !== null,
    ).toBe(matchDisplay === "detailed");
    await waitFor(() =>
      expect(screen.getByRole("button", { name: "Apply" })).toBeEnabled(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    expect(remember).toHaveBeenCalledWith(expect.objectContaining({ matchDisplay }));
    expect(apply).not.toHaveBeenCalled();
  },
);
it("offers match display for text searches without showing Similar-only weight controls", () => {
  const { apply, remember } = setup({ ...DEFAULT_SEARCH_STATE, query: "fire" });
  expect(screen.queryByText("Content searched for your query.")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Explanation details" }));
  fireEvent.mouseDown(screen.getByRole("combobox", { name: "Match display" }));
  fireEvent.click(screen.getByText("Matching sections", { exact: true }));
  expect(screen.queryByRole("switch", { name: "Show smaller weights" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Apply" }));
  expect(remember).toHaveBeenCalledWith(
    expect.objectContaining({ matchDisplay: "sections" }),
  );
  expect(apply).not.toHaveBeenCalled();
});

it.each([
  { parts: [], message: "Select at least one section." },
  {
    parts: ["unavailable-section"],
    message: "Some selected sections are unavailable. Choose the sections again.",
  },
])(
  "explains invalid Custom sections in the overview and lets Choose sections repair them ($parts)",
  async ({ parts, message }) => {
    const { apply } = setup({
      ...search,
      sourceSections: "custom",
      similarityGeneration: "generation-1",
      similarity: { ...search.similarity, parts },
    });
    await waitFor(() => expect(screen.getByText(message)).toBeVisible());
    expect(screen.getByRole("button", { name: "Apply" })).toBeDisabled();
    fireEvent.click(screen.getByRole("button", { name: "Choose sections" }));
    const all = await screen.findByRole("checkbox", { name: "Select all" });
    fireEvent.click(all);
    expect(screen.queryByText(message)).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Back to search settings" }));
    expect(screen.getByRole("button", { name: "Apply" })).toBeEnabled();
    fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    expect(apply).toHaveBeenCalledWith(
      expect.objectContaining({
        sourceSections: "all",
        similarity: { ...search.similarity, parts: null },
      }),
      "bge-base",
    );
  },
);

it("applies the model and section draft together after returning from the section editor", async () => {
  window.history.replaceState(null, "", "/search?page=2");
  const history = createBrowserHistory();
  const router = createAtlasRouter(history);
  try {
    api.parts.mockImplementation(async ({ search_profile }) => ({
      ...similarityPartsFixture("generation-1"),
      search_profile,
    }));
    const { apply, remember } = setup(search, DEFAULT_SEARCH_PREFERENCES, router);
    remember.mockImplementation(() => {
      // A model preference can trigger a page correction immediately.
      history.replace("/search?search_profile=embeddinggemma");
      return true;
    });
    fireEvent.click(screen.getByText("Advanced settings"));
    fireEvent.mouseDown(screen.getByRole("combobox", { name: "Search model" }));
    fireEvent.click(
      await screen.findByText("EmbeddingGemma", {
        selector: ".ant-select-item-option-content",
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Choose sections" }));
    fireEvent.click(await screen.findByRole("checkbox", { name: "Reset" }));
    fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    expect(remember).not.toHaveBeenCalled();
    await waitFor(() =>
      expect(remember).toHaveBeenCalledWith(expect.any(Object), "embeddinggemma"),
    );
    expect(apply).toHaveBeenCalledWith(
      expect.objectContaining({
        sourceSections: "custom",
        similarity: expect.objectContaining({ parts: ["description-b"] }),
      }),
      "embeddinggemma",
    );
    expect(history.canGoBack()).toBe(false);
  } finally {
    history.destroy();
  }
});
