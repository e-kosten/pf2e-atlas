import { fireEvent, render, screen } from "@testing-library/react";
import { useRef, useState } from "react";
import { EncounterModal, EncounterModalProvider } from "./EncounterModal";
beforeEach(() => {
  vi.stubGlobal("innerHeight", 768);
  vi.stubGlobal("innerWidth", 1024);
});
afterEach(() => {
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});
function Form() {
  const area = useRef<HTMLDivElement>(null);
  const [draft, setDraft] = useState("");
  return (
    <EncounterModalProvider area={area}>
      <div ref={area}>
        <main className="workspace-grid" />
      </div>
      <EncounterModal
        title="Encounter form"
        open
        wrapClassName="test-encounter-wrapper"
        classNames={{ body: "test-encounter-body" }}
      >
        <input
          aria-label="Draft"
          value={draft}
          onChange={(event) => setDraft(event.target.value)}
        />
      </EncounterModal>
    </EncounterModalProvider>
  );
}
function mount(bounds: DOMRect) {
  vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (
    this: HTMLElement,
  ) {
    return this.classList.contains("workspace-grid") ? bounds : new DOMRect();
  });
  render(<Form />);
}
it("anchors within visible work area without moving, losing focus, or resetting scroll when typing", () => {
  mount(new DOMRect(40, 100, 1000, 800));
  const wrapper = document.querySelector<HTMLElement>(".test-encounter-wrapper")!;
  expect(wrapper.style.paddingTop).toBe("153.44px");
  expect(wrapper.style.paddingLeft).toBe("56px");
  const placement = () => [
    wrapper.style.paddingTop,
    wrapper.style.paddingLeft,
    wrapper.style.paddingBottom,
    wrapper.style.paddingRight,
  ];
  const before = placement();
  const body = document.querySelector<HTMLElement>(".test-encounter-body")!;
  body.scrollTop = 25;
  const input = screen.getByRole("textbox", { name: "Draft" });
  input.focus();
  fireEvent.change(input, { target: { value: "Typing" } });
  expect(input).toHaveValue("Typing");
  expect(placement()).toEqual(before);
  expect(input).toHaveFocus();
  expect(body.scrollTop).toBe(25);
});
it("uses usable viewport space when the encounter workspace is completely outside it", () => {
  mount(new DOMRect(0, -900, 1000, 800));
  const wrapper = document.querySelector<HTMLElement>(".test-encounter-wrapper")!;
  expect(wrapper.style.paddingTop).toBe("61.44px");
  expect(wrapper.style.paddingBottom).toBe("16px");
});

it("lets a short participant panel use the remaining viewport for form fields", () => {
  mount(new DOMRect(0, 100, 1000, 330));
  const wrapper = document.querySelector<HTMLElement>(".test-encounter-wrapper")!;
  expect(wrapper.style.paddingTop).toBe("153.44px");
  expect(wrapper.style.paddingBottom).toBe("16px");
});
