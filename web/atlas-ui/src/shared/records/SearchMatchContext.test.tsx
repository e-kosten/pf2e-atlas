import { renderWithAtlas as render } from "../../test/render";
import { parseSearchParams, selectedNavigation } from "../../app/urlState";
import { fireEvent, screen, within } from "@testing-library/react";
import type { SearchResultRow } from "../../generated/atlas";
import {
  summaryFixture,
  activityFixture,
  similarityEvidenceFixture,
} from "../../test/fixtures";
import { SearchMatchContext } from "./SearchMatchContext";
import { ReaderMatchNavigation } from "./ReaderMatchNavigation";
import { progressionLocation } from "../../app/progressionLocation";

const navigation = activityFixture("Breath Fire", "actors:firewyrm").navigation;
const row: SearchResultRow = {
  record: summaryFixture("actors:firewyrm", "Firewyrm"),
  matches: [],
  relationship_evidence: [],
  matching_sections: [
    {
      navigation,
      label: "Breath Fire",
      preview: { kind: "text", blocks: ["A cone of fire."], truncated: false },
    },
  ],
};
function renderMatches(
  props: Parameters<typeof SearchMatchContext>[0],
  onNavigate = vi.fn(),
) {
  return {
    ...render(
      <ReaderMatchNavigation.Provider value={onNavigate}>
        <SearchMatchContext matchDisplay="sections" {...props} />
      </ReaderMatchNavigation.Provider>,
    ),
    onNavigate,
  };
}

it("links each distinct contributed choice to its focused provider and respects hidden matches", () => {
  const provider = "feats-srd:HkbP5zbN2meRiP7w";
  const target = "spells-srd:sUr5KCpeE6AXfvPp";
  const contributor = "classfeatures:8dAm3ULUqaK4N5a7";
  const action = {
    provider,
    contributor,
    target,
    role: "offers" as const,
    decision: "/system/rules/1",
    clause_id: "choice",
    direction: "outgoing" as const,
    provider_label: "Psi Development",
    contributor_label: "The Tangible Dream",
    target_label: "Imaginary Weapon",
  };
  const props = {
    row: {
      record: summaryFixture(target, "Imaginary Weapon"),
      relationship_evidence: [],
      matches: [],
      progression_matches: {
        page: {
          number: 1,
          size: 3,
          total: 2,
          count: 2,
          has_more: false,
          next_page: null,
        },
        actions: [
          action,
          {
            ...action,
            provider: "feats-srd:KgD26HpSrKyciB8f",
            provider_label: "Parallel Breakthrough",
          },
        ],
      },
    },
    filter: { kind: "progression_with" as const, role: "offers" as const, contributor },
    generation: "current",
  };
  const view = render(<SearchMatchContext {...props} matchDisplay="sections" />);
  const links = screen.getAllByRole("link", { name: /View choice/ });
  expect(links).toHaveLength(2);
  for (const [index, choice] of props.row.progression_matches.actions.entries()) {
    const link = links[index];
    expect(link).toHaveAccessibleName(
      `View choice for ${choice.provider_label} with The Tangible Dream`,
    );
    const params = parseSearchParams(
      new URL(link.getAttribute("href")!, "http://localhost").search,
    );
    expect(progressionLocation(params)).toMatchObject({
      subject: { kind: "record", record_key: choice.provider },
      focus: {
        provider: choice.provider,
        contributor,
        target,
        decision: "/system/rules/1",
        role: "offers",
      },
    });
  }
  view.rerender(<SearchMatchContext {...props} matchDisplay="hidden" />);
  expect(screen.queryByRole("region", { name: "Matching progression" })).toBeNull();
});

it("shows named locations and excerpts with exact native destinations and deliberate primary navigation", () => {
  const { onNavigate } = renderMatches({ row, query: "fire" });
  const context = screen.getByRole("region", { name: "Search matches" });
  expect(
    within(context).getByRole("heading", { name: "Search matches for “fire”" }),
  ).toBeVisible();
  expect(within(context).getByText("A cone of fire.")).toBeVisible();
  const link = within(context).getByRole("link", { name: "Breath Fire" });
  expect(
    selectedNavigation(
      parseSearchParams(new URL(link.getAttribute("href")!, "http://localhost").search),
      navigation.record_key,
    ),
  ).toEqual(navigation);
  fireEvent.click(link, { metaKey: true });
  expect(onNavigate).not.toHaveBeenCalled();
  fireEvent.click(link);
  expect(onNavigate).toHaveBeenCalledExactlyOnceWith(navigation, link);
});

it("presents a structured table preview and quotes an exact phrase once", () => {
  renderMatches({
    query: '"Undead Skeletons"',
    row: {
      ...row,
      matching_sections: [
        {
          navigation,
          label: "Undead Skeletons",
          preview: { kind: "table", columns: ["Level", "Size", "Creature Name"] },
        },
      ],
    },
  });
  const context = screen.getByRole("region", { name: "Search matches" });
  expect(
    within(context).getByRole("heading", {
      name: 'Search matches for "Undead Skeletons"',
    }),
  ).toBeVisible();
  expect(within(context).getByText("Table · Level, Size, Creature Name")).toBeVisible();
  expect(within(context).getByRole("link", { name: "Undead Skeletons" })).toBeVisible();
});

it.each([undefined, "", "  "])(
  "shows server-provided matching sections without fabricating a query label (%s)",
  (query) => {
    renderMatches({ row, query });
    const context = screen.getByRole("region", { name: "Search matches" });
    expect(
      within(context).getByRole("heading", { name: "Search matches" }),
    ).toBeVisible();
    expect(within(context).getByRole("link", { name: "Breath Fire" })).toBeVisible();
  },
);

it("omits a search section when the server has no meaningful locations", () => {
  const { container } = renderMatches({
    row: { ...row, matching_sections: undefined },
    query: "fire",
  });
  expect(container).toBeEmptyDOMElement();
});

it("shows similarity coverage, contributions, caveats and both exact passage destinations without a text query", () => {
  const seed = {
    ...navigation,
    record_key: "hazards:brown-mold",
    embedded_path: [],
    field: "/system/description/value",
    source_fingerprint: "seed-source",
  };
  const similarity = similarityEvidenceFixture(navigation, seed);
  const { onNavigate } = renderMatches({
    row: { ...row, similarity },
    matchDisplay: "detailed" as const,
  });
  const context = screen.getByRole("region", { name: "Similarity comparison" });
  expect(
    within(context).getByText("1 of 2 selections have comparable content."),
  ).toBeVisible();
  expect(within(context).getByRole("table")).toHaveTextContent("Description");
  expect(within(context).getByRole("table")).toHaveTextContent(
    "No corresponding content",
  );
  expect(
    within(context).getByText(/Showing part of the comparison evidence/),
  ).toBeVisible();
  expect(
    within(context).getByText(/the score compares averaged vectors/),
  ).toBeVisible();
  expect(within(context).getByText("Source excerpt")).toBeVisible();
  expect(within(context).getByText("Matching excerpt")).toBeVisible();
  for (const [label, target] of [
    ["Seed description", seed],
    ["Candidate description", navigation],
  ] as const) {
    const link = within(context).getByRole("link", { name: label });
    expect(
      selectedNavigation(
        parseSearchParams(
          new URL(link.getAttribute("href")!, "http://localhost").search,
        ),
        target.record_key,
      ),
    ).toEqual(target);
    fireEvent.click(link, { metaKey: true });
    expect(onNavigate).not.toHaveBeenCalled();
  }
  const candidate = within(context).getByRole("link", {
    name: "Candidate description",
  });
  fireEvent.click(candidate);
  expect(onNavigate).toHaveBeenCalledExactlyOnceWith(navigation, candidate);
});

it("renders the candidate when seed evidence is absent", () => {
  render(
    <SearchMatchContext
      matchDisplay="detailed"
      row={{ ...row, similarity: similarityEvidenceFixture(navigation, null) }}
    />,
  );
  const context = screen.getByRole("region", { name: "Similarity comparison" });
  expect(within(context).queryByText("Source excerpt")).toBeNull();
  expect(within(context).queryByRole("link", { name: "Seed description" })).toBeNull();
  const candidate = within(context).getByRole("link", {
    name: "Candidate description",
  });
  expect(fireEvent.click(candidate, { metaKey: true })).toBe(true);
});

it("hides match explanations by default and supports both opt-in displays", () => {
  const props = {
    row: { ...row, similarity: similarityEvidenceFixture(navigation, null) },
    query: "fire",
  };
  const view = render(<SearchMatchContext {...props} />);
  expect(screen.queryByRole("region", { name: "Similarity comparison" })).toBeNull();
  expect(screen.queryByRole("region", { name: "Search matches" })).toBeNull();
  view.rerender(<SearchMatchContext {...props} matchDisplay="detailed" />);
  expect(screen.getByRole("region", { name: "Similarity comparison" })).toBeVisible();
  expect(
    screen.getByRole("heading", { name: "Search matches for “fire”" }),
  ).toBeVisible();
  view.rerender(<SearchMatchContext {...props} matchDisplay="sections" />);
  expect(screen.queryByRole("region", { name: "Similarity comparison" })).toBeNull();
  expect(screen.getByRole("region", { name: "Search matches" })).toBeVisible();
});

it("switches Similar results between compact matches and details without hiding both", () => {
  const props = {
    row: { ...row, similarity: similarityEvidenceFixture(navigation, null) },
  };
  const view = render(<SearchMatchContext {...props} matchDisplay="sections" />);
  let context = screen.getByRole("region", { name: "Search matches" });
  const href = within(context)
    .getByRole("link", { name: "Breath Fire" })
    .getAttribute("href");
  expect(within(context).getByText("A cone of fire.")).toBeVisible();
  expect(screen.queryByRole("region", { name: "Similarity comparison" })).toBeNull();
  expect(screen.queryByRole("table")).toBeNull();

  view.rerender(<SearchMatchContext {...props} matchDisplay="detailed" />);
  expect(screen.queryByRole("region", { name: "Search matches" })).toBeNull();
  context = screen.getByRole("region", { name: "Similarity comparison" });
  expect(within(context).getByRole("table")).toBeVisible();

  view.rerender(<SearchMatchContext {...props} matchDisplay="sections" />);
  context = screen.getByRole("region", { name: "Search matches" });
  expect(within(context).getByRole("link", { name: "Breath Fire" })).toHaveAttribute(
    "href",
    href,
  );
  expect(within(context).getByText("A cone of fire.")).toBeVisible();
  expect(screen.queryByRole("region", { name: "Similarity comparison" })).toBeNull();
});

it.each(["parts", "roles"] as const)(
  "collapses only %s that round to 0.0 percent and restores them without changing evidence",
  (kind) => {
    const similarity = similarityEvidenceFixture(navigation, null);
    const weights = [0.99901, 0.00049, 0.0005];
    const labels = ["Largest", "Smaller", "Visible boundary"];
    const roles = weights.map((weight, index) => ({
      key: { kind: "role" as const, role: "description" as const },
      role_label: labels[index],
      weight,
      score: 0.8,
      comparable: true,
    }));
    if (kind === "roles")
      similarity.roles = roles.map((role, index) => ({
        ...role,
        key: {
          kind: "role",
          role: (["description", "ability", "reset"] as const)[index],
        },
      }));
    else {
      similarity.roles = [];
      similarity.parts = roles.map((role, index) => ({
        ...role,
        part: {
          kind: "section",
          selector: `part-${index}`,
          label: labels[index],
          owner_label: "Source",
          owners: [],
          field: "/description",
          section_ordinal: index,
          role: "description",
          role_label: "Description",
          has_vectors: true,
          label_only: false,
          navigation,
        },
      }));
    }
    const original = JSON.stringify(similarity);
    const props = { row: { ...row, similarity }, matchDisplay: "detailed" as const };
    const view = render(<SearchMatchContext {...props} />);
    expect(within(screen.getByRole("table")).getAllByRole("row")).toHaveLength(3);
    expect(screen.getByRole("row", { name: /Largest/ })).toHaveTextContent("99.9%");
    expect(screen.getByRole("row", { name: /Visible boundary/ })).toHaveTextContent(
      "0.1%",
    );
    expect(screen.queryByText("0.0%")).toBeNull();
    expect(screen.getByText("1 smaller weight hidden.")).toBeVisible();
    expect(
      screen.getByText("1 of 2 selections have comparable content."),
    ).toBeVisible();
    view.rerender(<SearchMatchContext {...props} showSmallerWeights />);
    expect(within(screen.getByRole("table")).getAllByRole("row")).toHaveLength(4);
    expect(screen.getByRole("row", { name: /Smaller/ })).toHaveTextContent("0.0%");
    expect(screen.queryByText("1 smaller weight hidden.")).toBeNull();
    expect(JSON.stringify(similarity)).toBe(original);
    view.rerender(<SearchMatchContext {...props} />);
    expect(screen.queryByText("0.0%")).toBeNull();
  },
);

it.each([undefined, "fire"])(
  "hides match information without changing the result data (%s)",
  (query) => {
    const result = { ...row, similarity: similarityEvidenceFixture(navigation, null) };
    const original = JSON.stringify(result);
    const view = render(
      <SearchMatchContext
        row={result}
        query={query}
        matchDisplay="hidden"
        showSmallerWeights
      />,
    );
    expect(view.container).toBeEmptyDOMElement();
    view.rerender(
      <SearchMatchContext row={result} query={query} matchDisplay="sections" />,
    );
    expect(screen.getByRole("region", { name: "Search matches" })).toBeVisible();
    expect(screen.queryByRole("region", { name: "Similarity comparison" })).toBeNull();
    view.rerender(
      <SearchMatchContext row={result} query={query} matchDisplay="detailed" />,
    );
    expect(screen.getByRole("region", { name: "Similarity comparison" })).toBeVisible();
    view.rerender(
      <SearchMatchContext row={result} query={query} matchDisplay="hidden" />,
    );
    expect(view.container).toBeEmptyDOMElement();
    expect(JSON.stringify(result)).toBe(original);
  },
);
