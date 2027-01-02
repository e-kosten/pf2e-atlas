import { render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type {
  ProgressionGraphLinkView as Connection,
  ProgressionLinkView as Offer,
} from "../../generated/atlas";
import { spellChanges } from "./SpellChanges";

vi.mock("./ProgressionRelationship", () => ({
  ReadRecord: ({ label }: { label: string }) => <span>{label}</span>,
}));

function effect(
  id: string,
  address: string,
  text: string,
  {
    tradition = "arcane",
    alternative,
    context = "one",
    input = false,
  }: {
    tradition?: string;
    alternative?: string;
    context?: string;
    input?: boolean;
  } = {},
) {
  return {
    route: {
      kind: "effect",
      id,
      evidence: { record_key: "provider" },
      label: text,
      outcome: {
        spell_address: address,
        spell_input: input ? { label: "Prior choice" } : undefined,
        presentation: {
          spell_display: { reading: context, alternative },
          spell_placement: { kind: address === "slot" ? "capacity" : "acquisition" },
        },
        effect: {
          kind: "advancement",
          value: { kind: "spell", value: { tradition } },
        },
      },
    },
  } as unknown as Connection;
}

function display(rows: Connection[], complete: boolean, offers: Offer[] = []) {
  return <>{spellChanges(rows, offers, "source", vi.fn(), complete).changes}</>;
}

it("keeps the slot and folds only its exact, unambiguous learning supplier on a complete visit", () => {
  const offers = [
    {
      step: {
        provider: "provider",
        spell: {
          address: "slot",
          trigger: {},
          supplier_address: "learning",
          represented_address: "learning",
        },
      },
    } as unknown as Offer,
  ];
  const slot = effect("slot", "slot", "Gain one slot.");
  const learn = effect("learn", "learning", "Add a spell.");
  const separate = effect("other", "other", "Another source.");
  const rows = [slot, learn, separate];
  const { rerender } = render(display(rows, false, offers));
  expect(screen.getByText("Add a spell.")).toBeVisible();
  rerender(display(rows, true, offers));
  expect(screen.queryByText("Add a spell.")).toBeNull();
  expect(screen.getByText("Gain one slot.")).toBeVisible();
  expect(screen.getByText("Another source.")).toBeVisible();

  rerender(display(rows, true, [...offers, ...offers]));
  expect(screen.getByText("Add a spell.")).toBeVisible();
  rerender(display([learn, separate], true, offers));
  expect(screen.getByText("Add a spell.")).toBeVisible();
  rerender(display([...rows, effect("again", "learning", "Again.")], true, offers));
  expect(screen.getByText("Add a spell.")).toBeVisible();
  expect(screen.getByText("Again.")).toBeVisible();
  rerender(
    display(
      [slot, effect("bound", "learning", "Bound.", { input: true })],
      true,
      offers,
    ),
  );
  expect(screen.getByText("Bound.")).toBeVisible();
});

it("folds only equivalent alternatives and retains repeated awards and distinct readings", () => {
  const rows = [
    effect("1", "a", "Learn one.", { alternative: "same" }),
    effect("2", "b", "Learn one.", { alternative: "same" }),
    effect("3", "c", "Learn one.", { alternative: "same", tradition: "divine" }),
    effect("4", "d", "Learn one.", {
      alternative: "different",
      tradition: "divine",
      context: "two",
    }),
  ];
  const { rerender } = render(display(rows, false));
  expect(screen.getAllByText("Learn one.")).toHaveLength(4);
  rerender(display(rows, true));
  expect(screen.getAllByText("Learn one.")).toHaveLength(3);
  expect(screen.getAllByText("Read source")).toHaveLength(2);
});
