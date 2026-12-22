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

it("keeps direct companion context and separate reading actions", () => {
  const navigation = rootNavigation("classes:7s57JDCaiYYCAdFx");
  const read = details(
    {
      id: "companion",
      kind: "companion_access",
      level: null,
      evidence: null,
      label: "Companion access",
      companion_provider: {
        title: "Leshy Familiar",
        navigation: rootNavigation("feats-srd:7y1BCJLrdk9mKXlc"),
        contexts: [{ label: "Druid", navigation }],
      },
    },
    "Leshy Familiar",
    "A familiar",
  );
  const panel = screen.getByRole("complementary");
  expect(panel.textContent?.match(/Leshy Familiar/g)).toHaveLength(1);
  const follow = screen.getByRole("link", { name: "Druid" });
  const book = screen.getByRole("link", { name: "Read Druid" });
  expect(follow.getAttribute("href")).not.toEqual(book.getAttribute("href"));
  fireEvent.click(book);
  expect(read).toHaveBeenCalledWith(expect.anything(), navigation);
});

it("shows the Society restriction on its own direct choice", () => {
  details(
    {
      id: "special",
      kind: "companion_choice",
      choice: { kind: "special_choice", level: 2 },
      level: null,
      evidence: null,
      label: "Companion choice",
      notes: ["Pathfinder Society · 4 AcP", "Select as a level 2 class feat."],
    },
    "Leshy Companion",
    "Leshy Familiar",
  );
  expect(screen.getByRole("complementary")).toHaveTextContent(
    /4 AcP.*level 2 class feat/,
  );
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
