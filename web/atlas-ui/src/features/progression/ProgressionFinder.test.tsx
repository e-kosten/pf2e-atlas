import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { findProgressionSubjects } from "../../api/atlasApi";
import { ProgressionFinder } from "./ProgressionFinder";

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
