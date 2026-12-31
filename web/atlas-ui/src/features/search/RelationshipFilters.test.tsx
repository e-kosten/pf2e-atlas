import { ConfigProvider } from "antd";
import { fireEvent, render, screen, within } from "@testing-library/react";
import { LinkFilterControls } from "../../shared/filters/LinkFilterControls";
import { linkLeaf } from "../../shared/filters/linkPredicates";
import { rootNavigation } from "../../shared/records/useReferenceReading";
const leaf = linkLeaf(
  {
    direction: "incoming",
    include_contents: true,
    selection: {
      ...rootNavigation("equipment:secret-id"),
      embedded_path: [
        { collection: "items", identity: { SnapshotLocal: { index: 0 } } },
      ],
      source_fingerprint: "checked-source",
    },
  },
  "one",
);
function setup(filter = leaf as import("../../generated/atlas").QueryPredicate) {
  const edit = vi.fn().mockReturnValue(null),
    remove = vi.fn();
  const view = render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <LinkFilterControls
        filter={filter}
        title={() => "Leather Armor"}
        onEdit={edit}
        onRemove={remove}
      />
    </ConfigProvider>,
  );
  return { edit, remove, view };
}
it("shows human link labels and exact scope without IDs", () => {
  const { view } = setup();
  expect(
    screen.getByRole("button", { name: "Links to Leather Armor; Whole entry" }),
  ).toBeInTheDocument();
  expect(view.container).not.toHaveTextContent("secret-id");
});
it("passes the selected relationship and its opener to edit and removes only that leaf", () => {
  const other = linkLeaf({ ...leaf.relationship, direction: "outgoing" }, "two");
  const { edit, remove } = setup({ kind: "all_of", children: [other, leaf] });
  const chips = screen.getAllByRole("group", { name: "Relationship filter" });
  expect(chips).toHaveLength(2);
  const chip = within(chips[1]);
  const opener = chip.getByRole("button", { name: /Links to Leather Armor/ });
  fireEvent.click(opener);
  expect(edit).toHaveBeenCalledExactlyOnceWith(leaf, opener);
  fireEvent.click(chip.getByRole("button", { name: "Remove relationship filter" }));
  expect(remove).toHaveBeenCalledExactlyOnceWith(leaf);
});
it("keeps grouped OR and NOT links out of independent chips", () => {
  setup({
    kind: "any_of",
    children: [leaf, { kind: "not", predicate: { ...leaf, clause_id: "two" } }],
  });
  expect(screen.queryByRole("group", { name: "Relationship filter" })).toBeNull();
  expect(screen.queryByText(/Grouped filters/)).toBeNull();
});
