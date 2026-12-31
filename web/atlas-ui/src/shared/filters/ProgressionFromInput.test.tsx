import { render, screen, fireEvent } from "@testing-library/react";
import { detailFixture } from "../../test/fixtures";
import { ProgressionFromInput } from "./ProgressionFromInput";
import {
  ProgressionFromPickerContext,
  type ProgressionFromPickerProps,
} from "./ProgressionFromPickerContext";

const provider = "feats-srd:HkbP5zbN2meRiP7w";
const contributor = "classfeatures:8dAm3ULUqaK4N5a7";

function Picker({ contributionRole, onSelect }: ProgressionFromPickerProps) {
  const detail = detailFixture(contributor, "The Tangible Dream");
  return (
    <button
      onClick={() =>
        onSelect({ record: detail.record, detail, artifact_generation: "generation" })
      }
    >
      Pick for {contributionRole}
    </button>
  );
}

it("shows the input only for direct supported roles and lets either anchor stand alone", () => {
  const change = vi.fn();
  const renderInput = (props: Partial<Parameters<typeof ProgressionFromInput>[0]>) => (
    <ProgressionFromPickerContext value={Picker}>
      <ProgressionFromInput
        recordKey={provider}
        contributor=""
        linkTypes={["offers"]}
        mode="direct"
        records={[
          { record_key: provider, title: "Psi Development", source: "Dark Archive" },
          {
            record_key: contributor,
            title: "The Tangible Dream",
            source: "Dark Archive",
          },
        ]}
        generation="generation"
        draftIdentity={() => "draft"}
        canPick
        excluded={false}
        onRecordChange={change}
        onLinkTypesChange={vi.fn()}
        onModeChange={vi.fn()}
        {...props}
      />
    </ProgressionFromPickerContext>
  );
  const view = render(renderInput({ mode: "indirect" }));
  expect(screen.queryByText("Contributed by")).toBeNull();
  expect(screen.queryByRole("button", { name: "Choose contributor" })).toBeNull();
  view.rerender(renderInput({ linkTypes: ["offers", "grants"] }));
  expect(screen.queryByText("Contributed by")).toBeNull();
  expect(screen.queryByRole("button", { name: "Choose contributor" })).toBeNull();
  view.rerender(renderInput({ linkTypes: ["conditional_grants"] }));
  fireEvent.click(screen.getByRole("button", { name: "Choose contributor" }));
  fireEvent.click(screen.getByRole("button", { name: "Pick for conditional_grants" }));
  expect(change).toHaveBeenLastCalledWith(provider, contributor);
  view.rerender(renderInput({ contributor }));
  expect(
    screen.getByRole("button", { name: "Change contributor The Tangible Dream" }),
  ).toBeVisible();
  expect(
    screen.getByRole("button", { name: "Change starting record Psi Development" }),
  ).toBeVisible();
  expect(screen.queryByRole("combobox", { name: "Progression depth" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Clear starting record" }));
  expect(change).toHaveBeenLastCalledWith("", contributor);
  fireEvent.click(screen.getByRole("button", { name: "Clear contributor" }));
  expect(change).toHaveBeenLastCalledWith(provider, "");
});
