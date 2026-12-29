import { renderWithAtlas as render } from "../../test/render";
import { screen, waitFor, within } from "@testing-library/react";
import { ConfigProvider } from "antd";
import { activityFixture, detailFixture, knownFact } from "../../test/fixtures";
import { RecordReferenceDrawer } from "./RecordReferenceDrawer";

const wrapper = ({ children }: { children: React.ReactNode }) => (
  <ConfigProvider theme={{ token: { motion: false } }}>{children}</ConfigProvider>
);

it.each([undefined, 0, 3, 8])(
  "puts only requested rank %s into the native full-page link",
  (rank) => {
    const detail = detailFixture("spells:fireball", "Fireball");
    detail.selected = { ...detail.selected, spell_rank: 3 };
    render(
      <RecordReferenceDrawer
        destination={{ kind: "record", navigation: detail.selected }}
        anchor={document.createElement("button")}
        detail={detail}
        requestedNavigation={{ ...detail.selected, spell_rank: rank }}
        loading={false}
        onClose={vi.fn()}
        onReference={vi.fn()}
      />,
      { wrapper },
    );
    expect(
      screen.getByRole("link", { name: "Open reference full page" }),
    ).toHaveAttribute(
      "href",
      "/records/spells:fireball" + (rank === undefined ? "" : "?rank=" + rank),
    );
  },
);

it("groups identity facts in the Drawer header without repeating the title or showing a passive activation", () => {
  const detail = detailFixture("actionspf2e:treat-wounds", "Treat Wounds");
  detail.presentation.classification = "Rule";
  detail.presentation.identity.publication = "Pathfinder Player Core";
  detail.presentation.identity.traits = [
    {
      trait_key: "trait:healing",
      kind: "trait",
      label: "Healing",
      value: "healing",
    },
  ];
  detail.presentation.body = {
    kind: "activity",
    value: {
      ...activityFixture("Treat Wounds"),
      action_cost: knownFact({ glyph: null, label: "passive" }),
    },
  };
  detail.presentation.content = [
    {
      locator: {
        record: detail.record.record_key,
        embedded_path: [],
        field: "/system/description/value",
      },
      role: "description",
      source_fingerprint: null,
      body: {
        kind: "plain",
        text: "Requirements: a healer's toolkit. Spend 10 minutes treating one injured living creature.",
      },
    },
  ];
  render(
    <RecordReferenceDrawer
      destination={{ kind: "record", navigation: detail.selected }}
      anchor={null}
      detail={detail}
      loading={false}
      onClose={vi.fn()}
      onReference={vi.fn()}
    />,
    { wrapper },
  );

  const heading = screen.getByRole("heading", { name: "Treat Wounds" });
  const header = within(heading.closest("header")!);
  expect(screen.getByRole("dialog", { name: "Treat Wounds" })).toBeInTheDocument();
  expect(header.getByText("Rule")).toBeVisible();
  expect(header.getByText("Healing")).toBeVisible();
  const source = header.getByText("Pathfinder Player Core").parentElement;
  expect(source).toBeVisible();
  expect(source).toHaveTextContent("Source: Pathfinder Player Core");
  expect(screen.queryByText("Activation")).toBeNull();
  expect(screen.queryByText("passive")).toBeNull();
  expect(header.queryByRole("heading", { name: "Description" })).toBeNull();
  expect(screen.queryByRole("heading", { name: "Description" })).toBeNull();
  expect(screen.getByText(/Requirements: a healer's toolkit/)).toBeVisible();
});

it("shows the projected creature title and scenario guidance in the Drawer", () => {
  const detail = detailFixture("actors:prefect", "Prefect (Fist)");
  detail.record = {
    ...detail.record,
    source_title: "Prefect (Fist) (3-4)",
    creature_display: {
      qualifiers: [],
      uses: [{ id: "party-3-4", label: "Party levels 3–4" }],
      scenario_context: "Party levels 3–4",
    },
  };
  detail.presentation.identity = detail.record;
  render(
    <RecordReferenceDrawer
      destination={{ kind: "record", navigation: detail.selected }}
      anchor={null}
      detail={detail}
      loading={false}
      onClose={vi.fn()}
      onReference={vi.fn()}
    />,
    { wrapper },
  );
  const heading = screen.getByRole("heading", { name: "Prefect (Fist)" });
  expect(
    within(heading.closest("header")!).getByText("Party levels: 3–4"),
  ).toBeVisible();
  expect(screen.queryByText("Prefect (Fist) (3-4)")).toBeNull();
});

it("retains the focused heading when an initially pending document arrives", async () => {
  const props = {
    anchor: null,
    onClose: vi.fn(),
    destination: {
      kind: "record" as const,
      navigation: detailFixture("spells:fear", "Fear").selected,
    },
    onReference: vi.fn(),
  };
  const { rerender } = render(
    <RecordReferenceDrawer
      {...props}
      destination={props.destination}
      detail={undefined}
      loading
    />,
    { wrapper },
  );
  const heading = screen.getByRole("heading", { name: "Reference" });
  await waitFor(() => expect(heading).toHaveFocus());
  rerender(
    <RecordReferenceDrawer
      {...props}
      destination={{
        kind: "record",
        navigation: detailFixture("spells:fear", "Fear").selected,
      }}
      detail={detailFixture("spells:fear", "Fear")}
      loading={false}
    />,
  );
  expect(screen.getByRole("heading", { name: "Fear" })).toBe(heading);
  expect(heading).toHaveFocus();
});
