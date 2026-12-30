import { fireEvent, render, screen } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { useInspectorBookmark } from "./progressionInspectorBookmark";

it("keeps a deep inspector bookmark until the matching rows can be restored", () => {
  const remember = vi.fn();
  function Inspector({ pending }: { pending: boolean }) {
    const bookmark = useInspectorBookmark(
      {
        inspectorTop: 90,
        focus: { row: "field-medic", control: "/records/field-medic" },
      },
      remember,
      true,
      pending,
      false,
    );
    return (
      <aside>
        <h4 tabIndex={-1}>Trained in Medicine</h4>
        <div
          data-testid="inspector"
          ref={(element) => {
            bookmark.scroller.current = element;
            if (element) {
              // JSDOM returns no layout boxes even for this visible inspector.
              Object.defineProperty(element, "getClientRects", {
                configurable: true,
                value: () => [element.getBoundingClientRect()],
              });
              Object.defineProperty(element, "clientHeight", {
                configurable: true,
                value: 150,
              });
              Object.defineProperty(element, "scrollHeight", {
                configurable: true,
                value: pending ? 150 : 320,
              });
            }
          }}
          onScroll={bookmark.onScroll}
        >
          {!pending && (
            <div data-inspector-row="field-medic">
              <a href="/records/field-medic">Field Medic</a>
            </div>
          )}
        </div>
      </aside>
    );
  }

  const view = render(<Inspector pending />);
  const scroller = screen.getByTestId("inspector");
  fireEvent.scroll(scroller);
  expect(scroller.scrollTop).toBe(0);
  expect(remember).not.toHaveBeenCalled();

  view.rerender(<Inspector pending={false} />);
  expect(scroller.scrollTop).toBe(90);
  expect(screen.getByRole("link", { name: "Field Medic" })).toHaveFocus();
});
