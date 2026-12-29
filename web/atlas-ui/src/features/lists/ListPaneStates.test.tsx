import { renderWithAtlas as render } from "../../test/render";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, screen } from "@testing-library/react";
import type { ComponentProps } from "react";
import { ListBrowseHeader } from "./ListBrowseHeader";
import { ListItemsPane } from "./ListItemsPane";

const infoProps: ComponentProps<typeof ListBrowseHeader> = {
  list: undefined,
  loading: false,
  onAddRecords: vi.fn(),
  onEdit: vi.fn(),
  onRetry: vi.fn(),
};

describe("saved list local failure states", () => {
  it("shows a query failure and matching retry instead of falsely claiming not found", () => {
    const retry = vi.fn();
    render(
      <ListBrowseHeader
        {...infoProps}
        error={new Error("List request failed")}
        onRetry={retry}
      />,
    );
    expect(screen.getByRole("alert")).toHaveTextContent("Unable to load this list");
    expect(screen.queryByText("List not found")).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Retry list" }));
    expect(retry).toHaveBeenCalledOnce();
  });

  it("keeps a previously loaded list and its actions next to a refresh failure", () => {
    render(
      <ListBrowseHeader
        {...infoProps}
        error={new Error("Refresh failed")}
        list={{
          list_key: "list_research",
          slug: "research",
          name: "Research",
          tags: [],
          archived: false,
          item_count: 0,
          created_at: "2026-10-10",
          updated_at: "2026-10-10",
        }}
      />,
    );
    expect(screen.getByRole("heading", { name: "Research" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Add records" })).toBeVisible();
    expect(screen.getByRole("alert")).toHaveTextContent("Unable to refresh this list");
  });

  it("keeps the full description and tags in the list's About disclosure", async () => {
    render(
      <QueryClientProvider client={new QueryClient()}>
        <ListBrowseHeader
          {...infoProps}
          list={{
            list_key: "long-list",
            slug: "long-list",
            name: "Long list",
            description:
              "## Session prep\n\n" + "Detailed preparation notes. ".repeat(30),
            tags: Array.from({ length: 20 }, (_, index) => `Campaign tag ${index}`),
            archived: false,
            item_count: 120,
            created_at: "2026-10-10",
            updated_at: "2026-10-10",
          }}
        />
      </QueryClientProvider>,
    );
    expect(screen.getByRole("heading", { name: "Long list" })).toBeVisible();
    expect(screen.queryByLabelText("List tags")).not.toBeInTheDocument();
    const about = screen.getByRole("button", { name: "About" });
    fireEvent.click(about);
    expect(await screen.findByLabelText("List tags")).toHaveTextContent(
      "Campaign tag 19",
    );
    expect(about).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("heading", { name: "Session prep" })).toBeVisible();
    expect(
      screen.getByText("Detailed preparation notes. ".repeat(30).trim()),
    ).toBeInTheDocument();
  });

  it("keeps a removal failure in the items pane without borrowing detail or query retry", () => {
    render(
      <ListItemsPane
        error={new Error("Removal failed")}
        items={[]}
        loading={false}
        removingKey={null}
        selectedRecordKey={null}
        onRemove={vi.fn()}
        onSelect={vi.fn()}
      />,
    );
    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("Unable to remove record");
    expect(alert).toHaveTextContent("Use the record’s Remove button to try again");
    expect(screen.queryByRole("button", { name: /Retry/ })).not.toBeInTheDocument();
    expect(screen.getByRole("region", { name: "List items" })).toBeInTheDocument();
  });
});
