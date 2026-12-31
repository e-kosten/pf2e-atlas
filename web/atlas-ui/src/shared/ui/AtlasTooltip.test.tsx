import { ConfigProvider } from "antd";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { createRef } from "react";
import { AtlasTooltip } from "./AtlasTooltip";
import { ChoicePicker } from "./pickers/ChoicePicker";
import { ValueExplanation } from "./ValueExplanation";

function pointerOver(
  target: HTMLElement,
  pointerType: "mouse" | "touch",
  clientX = 12,
) {
  fireEvent.pointerOver(target, { pointerType, clientX });
}

it("preserves the trigger, refs and descriptions through keyboard Escape and activation", async () => {
  const outer = createRef<HTMLElement>();
  const inner = createRef<HTMLButtonElement>();
  const action = vi.fn();
  render(
    <>
      <p id="instructions">Keyboard instructions</p>
      <AtlasTooltip title="Edit the draft" ref={outer} onClick={action}>
        <button ref={inner} aria-describedby="instructions">
          Edit
        </button>
      </AtlasTooltip>
    </>,
  );
  const edit = screen.getByRole("button", { name: "Edit" });
  act(() => edit.focus());
  const tooltip = await screen.findByRole("tooltip");
  expect(tooltip).toHaveTextContent("Edit the draft");
  expect(edit).toHaveAttribute("aria-describedby", `instructions ${tooltip.id}`);
  expect(outer.current).toBe(edit);
  expect(inner.current).toBe(edit);
  fireEvent.keyDown(edit, { key: "Escape" });
  expect(screen.queryByRole("tooltip")).toBeNull();
  expect(edit).toHaveFocus();
  expect(edit).toHaveAttribute("aria-describedby", "instructions");
  fireEvent.click(edit);
  expect(action).toHaveBeenCalledOnce();
  expect(screen.queryByRole("tooltip")).toBeNull();
  act(() => {
    edit.blur();
    edit.focus();
  });
  expect(await screen.findByRole("tooltip")).toBeVisible();
  expect(inner.current).toBe(edit);
});

it("cancels pending captions on activation and closes after mouse leave", async () => {
  const action = vi.fn();
  render(
    <AtlasTooltip title="Roll options">
      <button onClick={action}>Roll</button>
    </AtlasTooltip>,
  );
  const roll = screen.getByRole("button", { name: "Roll" });
  vi.useFakeTimers();
  try {
    pointerOver(roll, "touch");
    fireEvent.pointerDown(roll, { pointerType: "touch" });
    fireEvent.click(roll);
    pointerOver(roll, "mouse");
    fireEvent.pointerDown(roll, { pointerType: "mouse" });
    fireEvent.click(roll);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(150);
    });
  } finally {
    vi.useRealTimers();
  }
  expect(action).toHaveBeenCalledTimes(2);
  expect(screen.queryByRole("tooltip")).toBeNull();

  fireEvent.pointerOut(roll, { pointerType: "mouse", clientX: 35 });
  pointerOver(roll, "mouse", 15);
  expect(await screen.findByRole("tooltip")).toBeVisible();
  fireEvent.pointerOut(roll, { pointerType: "mouse" });
  await waitFor(() => expect(screen.queryByRole("tooltip")).toBeNull());
});

it("cancels a pending hover when the document is hidden and resumes silently", async () => {
  const visibility = vi
    .spyOn(document, "visibilityState", "get")
    .mockReturnValue("visible");
  try {
    render(
      <AtlasTooltip title="Previous result">
        <button>Back</button>
      </AtlasTooltip>,
    );
    vi.useFakeTimers();
    pointerOver(screen.getByRole("button", { name: "Back" }), "mouse");
    visibility.mockReturnValue("hidden");
    fireEvent(document, new Event("visibilitychange"));
    visibility.mockReturnValue("visible");
    fireEvent(document, new Event("visibilitychange"));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(150);
    });
    expect(screen.queryByRole("tooltip")).toBeNull();
  } finally {
    vi.useRealTimers();
    visibility.mockRestore();
  }
});

it("lets a tooltip and its portalled explanation receive Escape before picker Back", async () => {
  const back = vi.fn();
  render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <ChoicePicker
        id="trait-choices"
        label="Traits"
        choices={[]}
        selected={[]}
        stateOf={() => "neutral"}
        onChange={() => {}}
        open
        onOpenChange={() => {}}
        text=""
        onTextChange={() => {}}
        reading={{
          content: (
            <ValueExplanation label="About the trait" content="The exact definition.">
              Trait details
            </ValueExplanation>
          ),
          origin: null,
          onBack: back,
          onDismiss: () => {},
        }}
      />
    </ConfigProvider>,
  );
  const explanation = await screen.findByRole("button", { name: /About the trait/ });
  fireEvent.click(explanation);
  const close = await screen.findByRole("button", { name: "Close explanation" });
  act(() => close.focus());
  expect(
    await screen.findByRole("tooltip", { name: "Close explanation" }),
  ).toHaveTextContent("Close explanation");
  fireEvent.keyDown(close, { key: "Escape" });
  expect(screen.queryByRole("tooltip", { name: "Close explanation" })).toBeNull();
  expect(close).toHaveFocus();
  expect(explanation).toHaveAttribute("aria-expanded", "true");
  expect(back).not.toHaveBeenCalled();

  fireEvent.keyDown(close, { key: "Escape" });
  await waitFor(() =>
    expect(screen.queryByRole("button", { name: "Close explanation" })).toBeNull(),
  );
  expect(back).not.toHaveBeenCalled();
  await waitFor(() => expect(explanation).toHaveFocus());

  fireEvent.keyDown(explanation, { key: "Escape" });
  expect(back).toHaveBeenCalledOnce();
});

it("waits for a newly focused anchor to become visible, then closes at the next full clip", async () => {
  const initialObserver = IntersectionObserver;
  let report: (visible: boolean) => void = () => {
    throw new Error("No tooltip anchor is being observed");
  };
  class ControlledObserver {
    constructor(notify: IntersectionObserverCallback) {
      report = (visible) => {
        const intersectionRect = DOMRect.fromRect({
          width: visible ? 30 : 0,
          height: visible ? 30 : 0,
        });
        notify(
          [{ intersectionRect } as IntersectionObserverEntry],
          this as unknown as IntersectionObserver,
        );
      };
    }
    observe() {}
    disconnect() {}
  }

  vi.stubGlobal("IntersectionObserver", ControlledObserver);
  try {
    render(
      <AtlasTooltip title="Remove rule">
        <button>Remove</button>
      </AtlasTooltip>,
    );
    const remove = screen.getByRole("button", { name: "Remove" });
    act(() => remove.focus());
    act(() => report(false));
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(remove).not.toHaveAttribute("aria-describedby");

    act(() => report(true));
    const tooltip = await screen.findByRole("tooltip", { name: "Remove rule" });
    expect(remove).toHaveAttribute("aria-describedby", tooltip.id);

    act(() => report(false));
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(remove).toHaveFocus();

    act(() => {
      remove.blur();
      remove.focus();
    });
    fireEvent.keyDown(remove, { key: "Escape" });
    act(() => report(true));
    expect(screen.queryByRole("tooltip")).toBeNull();
    expect(remove).toHaveFocus();
  } finally {
    vi.stubGlobal("IntersectionObserver", initialObserver);
  }
});
