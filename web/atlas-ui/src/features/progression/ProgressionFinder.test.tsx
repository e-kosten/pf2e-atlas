import { RouterTestContext } from "../../test/router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, renderHook, screen, waitFor } from "@testing-library/react";
import { findProgressionSubjects } from "../../api/atlasApi";
import { ProgressionFinder, useFinderVisitKey } from "./ProgressionFinder";

vi.mock("../../api/atlasApi", () => ({
  findProgressionSubjects: vi.fn(),
}));

it("commits a settled category once while its Results URL is still updating", async () => {
  vi.mocked(findProgressionSubjects).mockResolvedValue({
    artifact_generation: "generation",
    matches: [],
    next_offset: null,
  });
  const client = new QueryClient();
  const onCriteria = vi.fn();

  function finder() {
    return (
      <QueryClientProvider client={client}>
        <ProgressionFinder
          active
          criteria={{ text: "", category: "skills" }}
          focusSearch={false}
          generation="generation"
          getBookmark={() => ({ scroll: 0 })}
          onActivateResult={vi.fn()}
          onCriteria={onCriteria}
          onEdit={vi.fn()}
          onReload={vi.fn()}
          setBookmark={vi.fn()}
        />
      </QueryClientProvider>
    );
  }

  const { rerender } = render(finder());
  await screen.findByText("No matching progression subjects.");
  fireEvent.click(screen.getByRole("button", { name: "Archetypes" }));
  await waitFor(() =>
    expect(onCriteria).toHaveBeenCalledWith({ text: "", category: "archetypes" }),
  );

  rerender(finder());
  rerender(finder());
  expect(onCriteria).toHaveBeenCalledTimes(1);
});

it("binds the initial generation in place and resets the finder for a new generation or visit", () => {
  const { result, rerender } = renderHook(
    ({ visit, generation }: { visit: string; generation?: string }) =>
      useFinderVisitKey(visit, generation),
    { initialProps: { visit: "one", generation: undefined as string | undefined } },
  );
  const initial = result.current;
  rerender({ visit: "one", generation: "A" });
  expect(result.current).toBe(initial);
  rerender({ visit: "one", generation: "B" });
  const updated = result.current;
  expect(updated).not.toBe(initial);
  rerender({ visit: "two", generation: "B" });
  expect(result.current).not.toBe(updated);
});

it("labels rare directory groups and only reports linked heritage counts on ancestries", async () => {
  const entry = (label: string, count: number) => ({
    node: { label, subject: { kind: "record" as const, record_key: label } },
    heritage_count: count,
    explorable: false,
    source: "Shared source",
  });
  vi.mocked(findProgressionSubjects).mockResolvedValue({
    artifact_generation: "generation",
    matches: [],
    next_offset: null,
    directory: [
      {
        key: "other",
        label: "Other ancestries",
        entries: [entry("Known", 2), entry("No links", 0)],
      },
      {
        key: "unlinked",
        label: "Other heritages",
        entries: [entry("Heritage without parent", 0)],
      },
    ],
  });
  render(
    <QueryClientProvider client={new QueryClient()}>
      <ProgressionFinder
        active
        criteria={{ text: "", category: "ancestries" }}
        focusSearch={false}
        generation="generation"
        getBookmark={() => ({ scroll: 0 })}
        onActivateResult={vi.fn()}
        onCriteria={vi.fn()}
        onEdit={vi.fn()}
        onReload={vi.fn()}
        setBookmark={vi.fn()}
      />
    </QueryClientProvider>,
  );
  const other = await screen.findByRole("list", { name: "Other ancestries" });
  expect(other).toHaveTextContent("2 heritages");
  expect(other).not.toHaveTextContent("0 heritages");
  expect(screen.getByRole("list", { name: "Other heritages" })).toHaveTextContent(
    "Heritage without parent",
  );
  expect(screen.getAllByText("Shared source")).toHaveLength(2);
  expect(screen.getByRole("button", { name: "Other heritages" })).toBeVisible();
});

it("shows the supplied count for a List-only heritage without changing its title", async () => {
  vi.mocked(findProgressionSubjects).mockResolvedValue({
    artifact_generation: "generation",
    matches: [],
    next_offset: null,
    directory: [
      {
        key: "versatile",
        label: "Versatile heritages",
        entries: [
          {
            node: {
              subject: { kind: "record", record_key: "heritages:example" },
              label: "Example heritage",
              list_only: true,
              option_count: 2,
            },
            explorable: false,
            heritage_count: 0,
          },
        ],
      },
    ],
  });
  render(
    <QueryClientProvider client={new QueryClient()}>
      <RouterTestContext>
        <ProgressionFinder
          active
          criteria={{ text: "", category: "ancestries" }}
          focusSearch={false}
          generation="generation"
          getBookmark={() => ({ scroll: 0 })}
          onActivateResult={vi.fn()}
          onCriteria={vi.fn()}
          onEdit={vi.fn()}
          onReload={vi.fn()}
          setBookmark={vi.fn()}
        />
      </RouterTestContext>
    </QueryClientProvider>,
  );
  const link = await screen.findByRole("link", { name: "Example heritage" });
  expect(link).toHaveAttribute("href", expect.stringContaining("view=list"));
  expect(link.closest("li")).toHaveTextContent("Leads to 2 options");
  expect(vi.mocked(findProgressionSubjects).mock.lastCall?.[0]).toMatchObject({
    include_option_counts: true,
  });
});
