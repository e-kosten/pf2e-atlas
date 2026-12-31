import { render, screen } from "@testing-library/react";
import { RecordRarity } from "./RecordRarity";

describe("RecordRarity", () => {
  it.each([
    ["common", "Common", "common"],
    ["uncommon", "Uncommon", "uncommon"],
    ["rare", "Rare", "rare"],
    ["unique", "Unique", "unique"],
    [" RARE ", "Rare", "rare"],
    ["legendary", "Legendary", null],
  ] as const)("renders rarity %s as %s", (rarity, label, role) => {
    render(<RecordRarity rarity={{ value: rarity, label: label }} />);
    const chip = screen.getByLabelText(`Rarity: ${label}`);
    expect(chip).toHaveTextContent(label);
    if (role) expect(chip.style.color).toBe(`var(--rarity-${role}-text)`);
    else expect(chip.style.color).not.toContain("--rarity-");
  });

  it.each([null, undefined, "", " "])("omits unavailable rarity %s", (rarity) => {
    const { container } = render(
      <RecordRarity
        rarity={rarity == null ? rarity : { value: rarity, label: rarity }}
      />,
    );
    expect(container).toBeEmptyDOMElement();
  });
});
