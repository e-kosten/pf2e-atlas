import { createDesktopTabHistory, retainsContextualDraft } from "./desktopTabHistory";
import { useDesktopHistoryGuard } from "./DesktopTabContext";
import { createMemoryHistory, RouterContextProvider } from "@tanstack/react-router";
import { renderHook, act, fireEvent, render, screen } from "@testing-library/react";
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

test("only the live owner of an exact adjacent step can retain a draft", async () => {
  const history = createMemoryHistory({ initialEntries: ["/search"] });
  const router = createAtlasRouter(history);
  const { result } = renderHook(
    () => ({
      ability: useContextualBack<boolean>(() => {}),
      preview: useContextualBack<boolean>(() => {}),
    }),
    {
      wrapper: ({ children }) => (
        <RouterContextProvider router={router}>{children}</RouterContextProvider>
      ),
    },
  );
  const base = history.location;
  act(() => {
    result.current.ability.enter(false, true);
  });
  const ability = history.location;
  act(() => {
    result.current.preview.enter(false, true);
  });
  const preview = history.location;
  const { ability: outer, preview: inner } = result.current;
  expect(outer.ownsTraversal(ability, base)).toBe(true);
  expect(outer.ownsTraversal(base, ability)).toBe(true);
  expect(inner.ownsTraversal(preview, ability)).toBe(true);
  expect(outer.ownsTraversal(preview, ability)).toBe(false);
  expect(inner.ownsTraversal(preview, base)).toBe(false);
  const foreign = { ...ability, state: { ...ability.state, __TSR_key: "foreign" } };
  expect(outer.ownsTraversal(foreign, base)).toBe(false);
  expect(inner.ownsTraversal(preview, foreign)).toBe(false);
  expect(inner.ownsTraversal({ ...preview, href: "/lists" }, ability)).toBe(false);
  await act(async () => history.back());
  await act(async () => history.forward());
  expect(inner.ownsTraversal(ability, history.location)).toBe(true);
  act(() => inner.retire(false));
  expect(inner.ownsTraversal(preview, ability)).toBe(false);
  expect(inner.ownsTraversal(ability, preview)).toBe(false);
});

test("desktop draft guard checks every pivot on Read and blocks writes and foreign entries", async () => {
  vi.stubGlobal("__ATLAS_DESKTOP_SETUP__", { historyNavigation: "windows" });
  try {
    const history = createDesktopTabHistory("/characters");
    const router = createAtlasRouter(history);
    let busy = false;
    const { result } = renderHook(
      () => {
        const ability = useContextualBack<number>(() => {});
        const preview = useContextualBack<number>(() => {});
        useDesktopHistoryGuard(
          () => (busy ? "pending" : "dirty"),
          (from, to) =>
            retainsContextualDraft(
              history,
              from,
              to,
              (a, b) => ability.ownsTraversal(a, b) || preview.ownsTraversal(a, b),
            ),
        );
        return { ability, preview };
      },
      {
        wrapper: ({ children }) => (
          <RouterContextProvider router={router}>{children}</RouterContextProvider>
        ),
      },
    );
    const step = async (action: () => void, index: number) => {
      await act(async () => {
        action();
      });
      expect(history.location.state.__TSR_index).toBe(index);
    };
    await step(() => result.current.ability.enter(0, 1), 1);
    await step(() => result.current.ability.enter(1, 2), 2);
    await step(() => result.current.ability.enter(2, 3), 3);
    await step(() => result.current.preview.enter(0, 1), 4);
    busy = true;
    await step(() => history.back(), 4);
    busy = false;
    await step(() => history.back(), 3);
    await step(() => history.forward(), 4);
    await step(() => history.back(), 3);
    await step(() => result.current.ability.returnToIndex(1), 1);
    await step(() => history.forward(), 2);
    await step(() => history.forward(), 3);
    await step(() => result.current.ability.returnToBase(), 0);
    await step(() => history.forward(), 1);
    await step(
      () =>
        history.push("/characters", {
          atlasContextualSteps: history.location.state.atlasContextualSteps,
        }),
      2,
    );
    await step(() => history.back(), 2);
    await step(() => history.go(-2), 2);
  } finally {
    vi.unstubAllGlobals();
  }
});

test("a draft can return to Read across the history limit without rebasing expired destinations", async () => {
  vi.stubGlobal("__ATLAS_DESKTOP_SETUP__", { historyNavigation: "windows" });
  try {
    const history = createDesktopTabHistory("/characters");
    const router = createAtlasRouter(history);
    const restore = vi.fn();
    const { result } = renderHook(
      () => {
        const ability = useContextualBack<number>(restore);
        useDesktopHistoryGuard(
          () => "dirty",
          (from, to) =>
            retainsContextualDraft(history, from, to, ability.ownsTraversal),
        );
        return ability;
      },
      {
        wrapper: ({ children }) => (
          <RouterContextProvider router={router}>{children}</RouterContextProvider>
        ),
      },
    );
    const push = async (index: number) => {
      await act(async () => {
        result.current.enter(index - 1, index);
      });
    };
    await push(1); // Rule links
    await push(2); // Read
    const read = history.location.state.__TSR_index;
    for (let i = 3; i <= 48; i++) await push(i);
    const base = history.location;
    await push(49);
    const child = history.location;
    const steps = child.state.atlasContextualSteps!;
    expect(steps).toHaveLength(48);
    const foreign = {
      ...child,
      state: {
        ...child.state,
        atlasContextualSteps: [{ ...steps[0]!, id: "foreign" }, ...steps.slice(1)],
      },
    };
    expect(result.current.ownsTraversal(base, foreign)).toBe(false);
    await act(async () => history.back());
    expect(history.location).toEqual(base);
    await act(async () => history.forward());
    expect(history.location).toEqual(child);
    await act(async () => {
      expect(result.current.returnToIndex(read)).toBe(true);
    });
    expect(history.location.state.__TSR_index).toBe(2);
    expect(restore).toHaveBeenLastCalledWith(2);
    await act(async () => history.go(47));
    expect(history.location.state.__TSR_index).toBe(49);
    expect(result.current.returnToIndex(0)).toBe(false);
    await push(50);
    await act(async () => {
      expect(result.current.returnToIndex(read)).toBe(true);
    });
    expect(restore).toHaveBeenLastCalledWith(2);
    await push(3);
    expect(result.current.returnToIndex(0)).toBe(false);
    expect(result.current.returnToIndex(1)).toBe(false);
    await act(async () => {
      expect(result.current.returnToIndex(read)).toBe(true);
    });
    expect(history.location.state.__TSR_index).toBe(read);
    for (let i = 3; i <= 51; i++) await push(i);
    expect(result.current.returnToIndex(read)).toBe(false);
    expect(result.current.returnToIndex(1)).toBe(false);
    expect(history.location.state.__TSR_index).toBe(51);
  } finally {
    vi.unstubAllGlobals();
  }
});
