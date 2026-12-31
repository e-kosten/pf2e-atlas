import { renderWithAtlas as render } from "../../test/render";
import { fireEvent, screen } from "@testing-library/react";
import { remasterInformationFixture } from "../../test/remasterFixtures";
import { RemasterInformation, SourceRemasterInformation } from "./RemasterInformation";
import { rootNavigation } from "./useReferenceReading";

it("renders projected explanation destinations as inline named Info actions with exact native and drawer navigation", () => {
  const content = remasterInformationFixture();
  const page = {
    ...rootNavigation("journals:changes"),
    embedded_path: [{ collection: "/pages", identity: { Stable: "spells" } }],
    field: "/text/content",
  };
  content.relationships[0].explanation_links = [
    { label: "Remaster Changes — Spells", navigation: page },
  ];
  const open = vi.fn();
  render(
    <RemasterInformation category={{ kind: "content", content }} onReference={open} />,
  );
  const explanation = screen.getByRole("link", { name: "Remaster Changes — Spells" });
  expect(explanation.getAttribute("href")).toContain("/records/journals:changes");
  expect(explanation.getAttribute("href")).toContain("at=");
  expect(explanation).toHaveTextContent(/^$/);
  expect(explanation.closest("p")).not.toBeNull();
  expect(explanation.closest("p")).toBe(screen.getByText("Renamed to:").closest("p"));
  expect(screen.queryByText("Remaster Changes — Spells")).toBeNull();
  fireEvent.click(explanation, { metaKey: true });
  expect(open).not.toHaveBeenCalled();
  fireEvent.click(explanation);
  expect(open).toHaveBeenCalledWith("journals:changes", explanation, page);
  expect(screen.queryByText("Sources")).toBeNull();
  expect(screen.queryByRole("button", { name: "Compare" })).toBeNull();
});

it("retains exact current destinations, distinct projected scopes and bounded information", () => {
  const content = remasterInformationFixture();
  content.relationships = [
    {
      ...content.relationships[0],
      id: "fighter",
      label: "Replaces (Fighter)",
      parts: [
        { kind: "text", text: "(Unavailable one and " },
        {
          kind: "reference",
          label: "Current title",
          navigation: rootNavigation("rules:current"),
        },
        { kind: "text", text: ")" },
      ],
      truncated: true,
    },
    {
      ...content.relationships[0],
      id: "ranger",
      label: "Replaces (Ranger)",
      parts: [{ kind: "text", text: "Unavailable one" }],
    },
  ];
  content.truncated = true;
  render(
    <RemasterInformation
      category={{ kind: "content", content }}
      onReference={vi.fn()}
    />,
  );
  expect(screen.getByText("Replaces (Fighter):").closest("p")).toHaveTextContent(
    "Replaces (Fighter): (Unavailable one and Current title)",
  );
  expect(screen.getByText("Replaces (Ranger):").closest("p")).toHaveTextContent(
    /^Replaces \(Ranger\): Unavailable one$/,
  );
  expect(screen.getByRole("link", { name: "Current title" })).toHaveAttribute(
    "href",
    "/records/rules:current",
  );
  expect(screen.getByText("More relationship information is available.")).toBeVisible();
  expect(screen.getByText("More remaster information is available.")).toBeVisible();
});

it.each([
  { kind: "empty" as const },
  {
    kind: "unavailable" as const,
    reason: "The selected entry has conflicting source origins.",
  },
  {
    kind: "error" as const,
    error: { code: "record_not_found" as const, message: "Unavailable" },
  },
])("renders source-entry availability and recovery for $kind", (category) => {
  const retry = vi.fn();
  const { container } = render(
    <SourceRemasterInformation
      category={category}
      onReference={vi.fn()}
      onReload={retry}
    />,
  );
  if (category.kind === "empty") expect(container).toBeEmptyDOMElement();
  expect(screen.queryByRole("link")).toBeNull();
  if (category.kind === "unavailable")
    expect(screen.getByText(category.reason)).toBeVisible();
  if (category.kind === "error") {
    expect(
      screen.getByText(/Source-entry remaster information could not be checked/),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(retry).toHaveBeenCalledOnce();
  }
});
