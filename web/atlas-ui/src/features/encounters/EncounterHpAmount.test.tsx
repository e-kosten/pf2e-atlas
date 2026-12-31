import { deferred } from "../../test/deferred";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { EncounterHpAmount } from "./EncounterHpAmount";

it("submits signed Enter once as raw Heal intent and keeps negative button inputs raw", async () => {
  const write = deferred<boolean>();
  const onAction = vi.fn().mockReturnValueOnce(write.promise).mockResolvedValue(true);
  const { rerender } = render(
    <EncounterHpAmount disabled={false} onAction={onAction} />,
  );
  const input = screen.getByLabelText("HP change");
  input.focus();
  fireEvent.change(input, { target: { value: "-10 + 2" } });
  fireEvent.keyDown(input, { key: "Enter", repeat: true });
  expect(onAction).not.toHaveBeenCalled();
  fireEvent.keyDown(input, { key: "Enter" });
  fireEvent.keyDown(input, { key: "Enter", repeat: true });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(onAction).toHaveBeenCalledExactlyOnceWith({ kind: "heal", amount: "-10 + 2" });
  rerender(<EncounterHpAmount disabled pending onAction={onAction} />);
  expect(input).toHaveFocus();
  expect(input).not.toBeDisabled();
  expect(input).toHaveAttribute("readonly");
  await act(async () => write.resolve(true));
  rerender(<EncounterHpAmount disabled={false} onAction={onAction} />);
  expect(input).toHaveValue("");
  expect(input).toHaveFocus();
  fireEvent.change(input, { target: { value: "-4" } });
  fireEvent.click(screen.getByRole("button", { name: "Damage" }));
  await waitFor(() =>
    expect(onAction).toHaveBeenLastCalledWith({ kind: "damage", amount: "-4" }),
  );
});

it("keeps Enter inert in the Damage-only review control", async () => {
  const onAction = vi.fn().mockResolvedValue(true);
  render(
    <EncounterHpAmount disabled={false} actions={["damage"]} onAction={onAction} />,
  );
  const input = screen.getByLabelText("HP change");
  fireEvent.change(input, { target: { value: "10" } });
  fireEvent.keyDown(input, { key: "Enter" });
  expect(onAction).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Damage" }));
  await waitFor(() => expect(input).toHaveValue(""));
  expect(onAction).toHaveBeenCalledExactlyOnceWith({ kind: "damage", amount: "10" });
});

it.each(["unconfirmed", "rejected"])(
  "retains a %s HP change and permits an explicit retry",
  async (failure) => {
    const onAction = vi.fn();
    if (failure === "unconfirmed") onAction.mockResolvedValueOnce(false);
    else onAction.mockRejectedValueOnce(new Error("Write failed"));
    onAction.mockResolvedValueOnce(true);
    render(<EncounterHpAmount disabled={false} onAction={onAction} />);
    const input = screen.getByLabelText("HP change");
    fireEvent.change(input, { target: { value: " 10 + 2 " } });
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "Damage" }));
    });
    expect(input).toHaveValue(" 10 + 2 ");
    expect(onAction).toHaveBeenCalledExactlyOnceWith({
      kind: "damage",
      amount: " 10 + 2 ",
    });
    fireEvent.click(screen.getByRole("button", { name: "Damage" }));
    await waitFor(() => expect(input).toHaveValue(""));
    expect(onAction).toHaveBeenCalledTimes(2);
    expect(onAction).toHaveBeenLastCalledWith({ kind: "damage", amount: " 10 + 2 " });
  },
);
