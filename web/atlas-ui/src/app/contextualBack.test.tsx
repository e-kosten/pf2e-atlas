import { createMemoryHistory, RouterContextProvider } from "@tanstack/react-router";
import { act, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { useContextualBack } from "./contextualBack";
import { createAtlasRouter } from "./router";

test("one history serves Back, Forward, and a named return across nested views", async () => {
  const history = createMemoryHistory({ initialEntries: ["/search"] });
  const router = createAtlasRouter(history);
  function Views() {
    const [reader, setReader] = useState(false);
    const [reference, setReference] = useState(false);
    const results = useContextualBack(setReader);
    const reading = useContextualBack(setReference, undefined, () =>
      setReference(false),
    );
    return (
      <>
        <output>{reference ? "Reference" : reader ? "Record" : "Results"}</output>
        <button
          onClick={() => {
            results.enter(false, true);
            setReader(true);
          }}
        >
          Read record
        </button>
        <button
          onClick={() => {
            reading.enter(false, true);
            setReference(true);
          }}
        >
          Read reference
        </button>
        <button
          onClick={() => {
            reading.enter(true, true);
            setReference(true);
          }}
        >
          Read from an open reference
        </button>
        <button onClick={() => reading.back()}>Back</button>
        <button onClick={() => results.returnToBase()}>Return to results</button>
        <button
          onClick={() => {
            results.retire();
            setReader(false);
            setReference(false);
          }}
        >
          Dismiss reader
        </button>
        <button
          onClick={() => {
            reading.retire();
            setReference(false);
          }}
        >
          Dismiss reference
        </button>
      </>
    );
  }
  render(
    <RouterContextProvider router={router}>
      <Views />
    </RouterContextProvider>,
  );
  const view = screen.getByRole("status");
  const click = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
  click("Read record");
  click("Read reference");
  expect(view).toHaveTextContent("Reference");

  await act(async () => history.back());
  expect(view).toHaveTextContent("Record");
  await act(async () => history.forward());
  expect(view).toHaveTextContent("Reference");
  click("Back");
  expect(view).toHaveTextContent("Record");
  await act(async () => history.forward());
  expect(view).toHaveTextContent("Reference");
  click("Return to results");
  expect(view).toHaveTextContent("Results");
  expect(history.canGoBack()).toBe(false);

  await act(async () => history.forward());
  expect(view).toHaveTextContent("Record");
  await act(async () => history.forward());
  expect(view).toHaveTextContent("Reference");
  await act(async () => history.back());
  click("Dismiss reference");
  expect(view).toHaveTextContent("Record");
  await act(async () => history.forward());
  expect(view).toHaveTextContent("Record");

  // A new route after an expired entry returns to the active record in one step.
  await act(async () => history.push("/lists"));
  await act(async () => history.back());
  expect(view).toHaveTextContent("Record");
  await act(async () => history.back());
  expect(view).toHaveTextContent("Results");

  click("Read record");
  click("Read from an open reference");
  expect(view).toHaveTextContent("Reference");
  click("Dismiss reader");
  expect(view).toHaveTextContent("Results");
  await act(async () => history.forward());
  await act(async () => history.forward());
  expect(view).toHaveTextContent("Results");
  await act(async () => history.back());
  expect(view).toHaveTextContent("Results");
  await act(async () => history.forward());
  await act(async () => history.forward());
  await act(async () => history.push("/lists"));
  await act(async () => history.back());
  expect(view).toHaveTextContent("Results");
  expect(history.canGoBack()).toBe(false);
});
