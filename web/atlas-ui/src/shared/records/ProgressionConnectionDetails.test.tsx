import { createRef } from "react";
import { fireEvent, render, screen } from "@testing-library/react";
import { RouterTestContext } from "../../test/router";
import type {
  ProgressionPathAccessView,
  ProgressionRequirementView,
  ProgressionResidualView,
} from "../../generated/atlas";
import { ProgressionConnectionDetails } from "./ProgressionConnectionDetails";
import { rootNavigation } from "./useReferenceReading";

function details(route: ProgressionPathAccessView, from: string, to: string) {
  const onReference = vi.fn((event: React.MouseEvent) => event.preventDefault());
  render(
    <RouterTestContext>
      <ProgressionConnectionDetails
        explanation={{
          from: { label: from },
          to: { label: to },
          label: "Connection",
          routes: [route],
        }}
        scroller={createRef()}
        heading={createRef()}
        pending={false}
        retry={vi.fn()}
        close={vi.fn()}
        onScroll={vi.fn()}
        onSelectEndpoint={vi.fn()}
        onReference={onReference}
      />
    </RouterTestContext>,
  );
  return onReference;
}

it("keeps ordinary and special paths under one provider with separate navigation and reading", () => {
  const step = {
    title: "Leaf Order",
    navigation: rootNavigation("classfeatures:u4nlOzPj2WHkIj9l"),
    level: 1,
  };
  const read = details(
    {
      id: "companion",
      kind: "companion_access",
      level: null,
      evidence: null,
      label: "Companion access",
      companion_provider: {
        special: false,
        record: {
          title: "Leshy Familiar",
          navigation: rootNavigation("feats-srd:7y1BCJLrdk9mKXlc"),
          contexts: [{ label: "Druid" }],
        },
        routes: [
          {
            special: false,
            steps: [
              {
                title: "Druidic Order",
                navigation: rootNavigation("classfeatures:8STJEFVJISujgpMR"),
              },
              { ...step, incoming: { kind: "choice" } },
            ],
            terminal: { kind: "grant" },
          },
          {
            special: true,
            steps: [
              {
                title: "Leshy Companion",
                navigation: rootNavigation("pathfinder-society-boons:Mu5GQ9ZEz3geAYxK"),
                label: "Pathfinder Society · 4 AcP",
              },
            ],
            terminal: { kind: "special_choice", level: 2 },
          },
        ],
      },
    },
    "Leshy Familiar",
    "A familiar",
  );
  const panel = screen.getByRole("complementary");
  expect(panel.textContent?.match(/Leshy Familiar/g)).toHaveLength(1);
  expect(panel).toHaveTextContent(
    /Druidic Order.*choose.*Leaf Order.*grants this option/,
  );
  expect(panel).toHaveTextContent(
    /Special access.*Leshy Companion.*4 AcP.*level 2 class feat/,
  );
  const follow = screen.getByRole("link", { name: step.title });
  const book = screen.getByRole("link", { name: "Read Leaf Order" });
  expect(follow.getAttribute("href")).not.toEqual(book.getAttribute("href"));
  fireEvent.click(book);
  expect(read).toHaveBeenCalledWith(expect.anything(), step.navigation);
});

it("presents shared steps once and keeps a restriction on its own choice", () => {
  const order = {
    title: "Druidic Order",
    navigation: rootNavigation("classfeatures:8STJEFVJISujgpMR"),
  };
  const routes = ["Leaf Order", "Spore Order"].map((title, i) => ({
    special: false,
    terminal: { kind: "grant" as const },
    steps: [
      order,
      {
        title,
        navigation: rootNavigation("classfeatures:order" + i),
        incoming: { kind: "choice" as const },
        label: i === 1 ? "Fungus leshy" : undefined,
      },
    ],
  }));
  details(
    {
      id: "companion",
      kind: "companion_access",
      level: null,
      evidence: null,
      label: "Companion access",
      companion_provider: {
        special: false,
        record: {
          title: "Leshy Familiar",
          navigation: rootNavigation("feats-srd:7y1BCJLrdk9mKXlc"),
        },
        routes,
      },
    },
    "Leshy Familiar",
    "A familiar",
  );
  expect(screen.getByRole("link", { name: "Druidic Order" })).toBeVisible();
  expect(
    screen.getByRole("link", { name: "Leaf Order" }).closest("li"),
  ).not.toHaveTextContent("Fungus leshy");
  expect(
    screen.getByRole("link", { name: "Spore Order" }).closest("li"),
  ).toHaveTextContent("Fungus leshy");
});

const clause = (name: string, id: string): ProgressionRequirementView => ({
  path: id,
  label: name,
  body: { kind: "record", qualification: "plain", record_key: id },
});
const bravery = clause("Bravery", "classfeatures:BraveryFeature01");
const other = clause("Another requirement", "feats:OtherRequirement");
function requirements(normal: ProgressionResidualView | undefined) {
  details(
    {
      id: "offer",
      kind: "offer",
      label: "Class feat",
      provider: "classes:FighterExample01",
      target: "feats:ResoundingBrave1",
      mechanism: { kind: "class_feat" },
      qualification: {
        prerequisite_policy: "applies",
        route_requirements: { kind: "required", requirements: [bravery, other] },
        normal_entry: normal,
      },
    },
    "Fighter",
    "Resounding Bravery",
  );
}

it("never falls back to the independent requirements when normal entry covers them", () => {
  requirements({ kind: "covered" });
  expect(screen.queryByText("Also requires")).toBeNull();
  expect(
    screen.getByText("Without assuming normal entry").nextElementSibling,
  ).toHaveTextContent("Bravery");
  expect(screen.getByText(/normally satisfies/)).toBeVisible();
});

it("shows only the residual condition in the primary normal entry list", () => {
  requirements({ kind: "required", requirements: [other] });
  const primary = screen.getByText("Also requires").nextElementSibling;
  expect(primary).toHaveTextContent("Another requirement");
  expect(primary).not.toHaveTextContent("Bravery");
  expect(
    screen.getByText("Without assuming normal entry").nextElementSibling,
  ).toHaveTextContent("Bravery");
});

it("uses independent requirements once when no normal entry was projected", () => {
  requirements(undefined);
  expect(screen.getByText("Also requires").nextElementSibling).toHaveTextContent(
    "Bravery",
  );
  expect(screen.queryByText("Without assuming normal entry")).toBeNull();
});

it("links the earlier grant while retaining the current possession requirement", () => {
  const support = rootNavigation("classfeatures:yksPhweBZYVCsE1A");
  const read = details(
    {
      id: "offer",
      kind: "offer",
      label: "Class feat",
      provider: "classes:bYDXk9HUMKOuym9h",
      target: "feats-srd:N7dTFxpjXGn4ddq8",
      mechanism: { kind: "class_feat" },
      qualification: {
        prerequisite_policy: "applies",
        route_requirements: {
          kind: "required",
          requirements: [
            {
              path: "familiar",
              label: "a familiar",
              body: { kind: "companion", capability: "familiar" },
            },
          ],
        },
        entry_evidence: [
          {
            path: "familiar",
            kind: "prior_companion_grant",
            level: 1,
            label: "Familiar (Witch) can grant a familiar at level 1",
            source: {
              record: "classes:bYDXk9HUMKOuym9h",
              embedded_path: [],
              field: "/system/items/familiar/uuid",
            },
            support,
          },
        ],
      },
    },
    "Witch",
    "Enhanced Familiar",
  );
  expect(screen.getByText("Also requires").nextElementSibling).toHaveTextContent(
    "a familiar",
  );
  expect(screen.queryByText("Without assuming normal entry")).toBeNull();
  fireEvent.click(screen.getByRole("link", { name: /Familiar \(Witch\) can grant/ }));
  expect(read).toHaveBeenCalledWith(expect.anything(), support);
});
