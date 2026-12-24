import { parseSearchParams, selectedNavigation } from "../../app/urlState";
import { ConfigProvider } from "antd";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { AtlasApiError, getRelationshipOccurrences } from "../../api/atlasApi";
import { summaryFixture } from "../../test/fixtures";
import { RelationshipEvidence } from "./RelationshipEvidence";
import { ReferenceHelpProvider } from "./ReferenceHelp";
import { rootNavigation } from "./useReferenceReading";
import { RouterTestContext } from "../../test/router";
import type {
  RecordRelationshipView,
  RelationshipClauseSummaryView,
  RelationshipEvidenceView,
} from "../../generated/atlas";

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getRelationshipOccurrences: vi.fn(),
}));
const api = vi.mocked(getRelationshipOccurrences);
const relationship = {
  direction: "incoming" as const,
  selection: rootNavigation("items:armor"),
  include_contents: true,
};
const constraint: RelationshipClauseSummaryView = {
  clause_id: "link",
  relationship: relationship,

  title: "Leather Armor",
  record: summaryFixture("items:armor", "Leather Armor"),
};
const occurrence: RecordRelationshipView = {
  source: {
    record: "actors:goblin",
    embedded_path: [],
    field: "/system/description/value",
  },
  source_navigation: {
    ...rootNavigation("actors:goblin"),
    source_fingerprint: "exact-source",
  },
  ordinal: 3,
  origin: "prepared_content",
  kind: "uuid",
  authored_target: "technical:uuid",
  occurrence_path: null,
  audiences: [],
  availability: null,
  destination: { kind: "resolved_record", target: rootNavigation("items:armor") },
  effect_label: null,
  source_title: "Goblin",
  target_title: "Leather Armor",
};
const evidence: RelationshipEvidenceView = {
  clause_id: "link",
  occurrences: [occurrence],
  page: { number: 1, size: 1, count: 1, total: 2, has_more: true, next_page: 2 },
};
function setup() {
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: 0 } },
  });
  const refresh = vi.fn(async () => {});
  const view = render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <RouterTestContext>
        <QueryClientProvider client={client}>
          <RelationshipEvidence
            evidence={evidence}
            filter={{
              kind: "relationship",
              clause_id: constraint.clause_id,
              relationship: relationship,
            }}
            summary={constraint}
            resultKey="actors:goblin"
            generation="generation-a"
            onRefresh={refresh}
          />
        </QueryClientProvider>
      </RouterTestContext>
    </ConfigProvider>,
  );
  return { ...view, refresh };
}
beforeEach(() => vi.clearAllMocks());

it("shows bounded provenance on demand and requests further pages with the complete checked constraint", async () => {
  api.mockResolvedValue({
    artifact_generation: "generation-a",
    clause: constraint,
    result_record: summaryFixture("actors:goblin", "Goblin"),
    occurrences: [{ ...occurrence, source_title: "Goblin equipment", ordinal: 4 }],
    page: { ...evidence.page, number: 2, has_more: false, next_page: null },
  });
  const view = setup();
  expect(api).not.toHaveBeenCalled();
  expect(screen.getByText("1 of 2 links")).toBeVisible();
  expect(screen.getByRole("link", { name: "Leather Armor" })).toBeVisible();
  const source = screen.getByRole("link", { name: "Goblin" });
  expect(
    selectedNavigation(
      parseSearchParams(
        new URL(source.getAttribute("href")!, "http://atlas.local").search,
      ),
      occurrence.source_navigation.record_key,
    ),
  ).toEqual(occurrence.source_navigation);
  expect(view.container).not.toHaveTextContent("technical:uuid");
  expect(view.container).not.toHaveTextContent("/system/description/value");
  fireEvent.click(screen.getByRole("button", { name: "Next links page" }));
  expect(await screen.findByRole("link", { name: "Goblin equipment" })).toBeVisible();
  expect(api).toHaveBeenCalledWith(
    {
      clause_id: constraint.clause_id,
      filter: {
        kind: "relationship",
        clause_id: constraint.clause_id,
        relationship: relationship,
      },
      result_record_key: "actors:goblin",
      page: { number: 2, size: 1 },
      expected_artifact_generation: "generation-a",
    },
    expect.any(AbortSignal),
  );
});

it("keeps occurrence failure local and delegates generation recovery to the search owner", async () => {
  api.mockRejectedValue(
    new AtlasApiError(409, "Changed", {
      code: "artifact_generation_changed",
      message: "Changed",
    }),
  );
  const view = setup();
  fireEvent.click(screen.getByRole("button", { name: "Next links page" }));
  expect(await screen.findByRole("alert")).toHaveTextContent(
    "Previously loaded links remain below.",
  );
  expect(screen.getByRole("link", { name: "Goblin" })).toBeVisible();
  expect(screen.getByRole("textbox")).toHaveValue("1");
  expect(screen.getByRole("button", { name: "Next links page" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Refresh results" }));
  await waitFor(() => expect(view.refresh).toHaveBeenCalledOnce());
  expect(api).toHaveBeenCalledOnce();
});

it("resets evidence paging and retained content when the exact relationship changes", async () => {
  api.mockResolvedValue({
    artifact_generation: "generation-a",
    clause: constraint,
    result_record: summaryFixture("actors:goblin", "Goblin"),
    occurrences: [{ ...occurrence, source_title: "Old evidence page", ordinal: 4 }],
    page: { ...evidence.page, number: 2, has_more: false, next_page: null },
  });
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false, gcTime: 0 } },
  });
  const content = (
    summary: RelationshipClauseSummaryView,
    preview: RelationshipEvidenceView,
  ) => (
    <ConfigProvider theme={{ token: { motion: false } }}>
      <RouterTestContext>
        <QueryClientProvider client={client}>
          <RelationshipEvidence
            evidence={preview}
            filter={{
              kind: "relationship",
              clause_id: summary.clause_id,
              relationship: summary.relationship,
            }}
            summary={summary}
            resultKey="actors:goblin"
            generation="generation-a"
          />
        </QueryClientProvider>
      </RouterTestContext>
    </ConfigProvider>
  );
  const view = render(content(constraint, evidence));
  fireEvent.click(screen.getByRole("button", { name: "Next links page" }));
  expect(await screen.findByRole("link", { name: "Old evidence page" })).toBeVisible();
  const next = {
    ...constraint,
    title: "Stunned",
    relationship: {
      ...relationship,
      selection: rootNavigation("conditions:stunned"),
    },
  };
  view.rerender(
    content(next, {
      ...evidence,
      occurrences: [
        {
          ...occurrence,
          source_title: "New exact evidence",
          target_title: "Stunned",
        },
      ],
    }),
  );
  expect(await screen.findByRole("link", { name: "New exact evidence" })).toBeVisible();
  expect(screen.queryByRole("link", { name: "Old evidence page" })).toBeNull();
  expect(screen.getByRole("textbox", { name: "Current links page" })).toHaveValue("1");
  expect(api).toHaveBeenCalledOnce();
});

it("treats a response generation mismatch as explicit result refresh recovery", async () => {
  api.mockResolvedValue({
    artifact_generation: "generation-b",
    clause: constraint,
    result_record: summaryFixture("actors:goblin", "Goblin"),
    occurrences: [],
    page: evidence.page,
  });
  const view = setup();
  fireEvent.click(screen.getByRole("button", { name: "Next links page" }));
  fireEvent.click(await screen.findByRole("button", { name: "Refresh results" }));
  await waitFor(() => expect(view.refresh).toHaveBeenCalledOnce());
});

it.each([
  { name: "result record", resultKey: "actors:other", clause: constraint },
  {
    name: "clause occurrence",
    resultKey: "actors:goblin",
    clause: { ...constraint, clause_id: "other" },
  },
  {
    name: "direction",
    resultKey: "actors:goblin",
    clause: {
      ...constraint,
      relationship: { ...relationship, direction: "outgoing" as const },
    },
  },
  {
    name: "contents scope",
    resultKey: "actors:goblin",
    clause: {
      ...constraint,
      relationship: { ...relationship, include_contents: false },
    },
  },
  {
    name: "source fingerprint",
    resultKey: "actors:goblin",
    clause: {
      ...constraint,
      relationship: {
        ...relationship,
        selection: {
          ...relationship.selection,
          source_fingerprint: "foreign",
        },
      },
    },
  },
])(
  "rejects evidence for a different $name while retaining the prior page",
  async ({ resultKey, clause }) => {
    api.mockResolvedValue({
      artifact_generation: "generation-a",
      clause,
      result_record: summaryFixture(resultKey, "Foreign result"),
      occurrences: [{ ...occurrence, source_title: "Foreign evidence" }],
      page: { ...evidence.page, number: 2, has_more: false, next_page: null },
    });
    setup();
    fireEvent.click(screen.getByRole("button", { name: "Next links page" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Unable to update links",
    );
    expect(screen.getByRole("link", { name: "Goblin" })).toBeVisible();
    expect(screen.queryByRole("link", { name: "Foreign evidence" })).toBeNull();
    expect(screen.getByRole("button", { name: "Retry" })).toBeEnabled();
    expect(api).toHaveBeenCalledOnce();
  },
);

it("keeps ordinary evidence navigation in the current reading host with its exact source address", () => {
  const globalReference = vi.fn();
  const localReference = vi.fn();
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <RouterTestContext>
      <QueryClientProvider client={client}>
        <ReferenceHelpProvider onReference={globalReference}>
          <ReferenceHelpProvider onHelp={vi.fn()} onReference={localReference}>
            <RelationshipEvidence
              evidence={evidence}
              filter={{ kind: "relationship", clause_id: "link", relationship }}
              summary={constraint}
              resultKey="actors:goblin"
              generation="generation-a"
            />
          </ReferenceHelpProvider>
        </ReferenceHelpProvider>
      </QueryClientProvider>
    </RouterTestContext>,
  );
  const link = screen.getByRole("link", { name: "Goblin" });
  fireEvent.click(link, { ctrlKey: true });
  expect(localReference).not.toHaveBeenCalled();
  expect(globalReference).not.toHaveBeenCalled();
  fireEvent.click(link);
  expect(localReference).toHaveBeenCalledExactlyOnceWith(
    occurrence.source_navigation.record_key,
    link,
    occurrence.source_navigation,
  );
  expect(globalReference).not.toHaveBeenCalled();
  expect(screen.queryByRole("dialog")).toBeNull();
});
