import * as api from "../../api/atlasApi";
import { atlasRouter } from "../../test/router";
import { RouterContextProvider } from "@tanstack/react-router";
import {
  act,
  fireEvent,
  render,
  renderHook,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { Button, ConfigProvider, Grid } from "antd";
import { useState } from "react";
import type { RecordDetailView } from "../../generated/atlas";
import { useRecordPreview } from "./useRecordPreview";
import { EffectReferenceLink } from "./EffectReferenceLink";
import { detailFixture } from "../../test/fixtures";
import { RecordPreviewDrawer } from "./RecordPreviewDrawer";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
// Exercise the local history and bookmark owner in isolation. The application
// router still owns explicit navigation, and contextual traversal has its own suite.
vi.mock("../../app/contextualBack", async (original) => ({
  ...(await original<typeof import("../../app/contextualBack")>()),
  useContextualBack: () => ({
    available: false,
    depth: 0,
    back: () => false,
    enter: () => undefined,
    retire: () => undefined,
    updateOrigin: () => undefined,
    replaceFrame: () => undefined,
    cancelLatest: () => undefined,
    ownsTraversal: () => false,
  }),
}));
function QueryWrapper({ children }: { children: import("react").ReactNode }) {
  const [client] = useState(
    () => new QueryClient({ defaultOptions: { queries: { retry: false } } }),
  );
  return (
    <RouterContextProvider router={atlasRouter}>
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    </RouterContextProvider>
  );
}

beforeEach(() => {
  vi.spyOn(api, "getRecordDetail").mockImplementation(async (request) => {
    const key = request.record_key;
    return {
      ...detailFixture(key, key === "actors:ghoul" ? "Ghoul" : undefined),
      artifact_generation: request?.expected_artifact_generation ?? "test-generation",
    };
  });
});
afterEach(() => vi.restoreAllMocks());

function PreviewFlow() {
  const preview = useRecordPreview(undefined, undefined, "inline");
  const selection = detailFixture("actors:ghoul").selected;
  return (
    <>
      <button
        onClick={(event) =>
          preview.open("actors:ghoul", event.currentTarget, selection)
        }
      >
        Original reference
      </button>
      {preview.destination && (
        <>
          <button
            onClick={(event) =>
              preview.open("rules:nested", event.currentTarget, {
                ...selection,
                record_key: "rules:nested",
              })
            }
          >
            Follow reference
          </button>
          <button onClick={preview.close}>Close preview</button>
        </>
      )}
    </>
  );
}

it("suppresses effect tooltips while reading and restores them after closing", async () => {
  function EffectFlow() {
    const preview = useRecordPreview();
    return (
      <>
        <EffectReferenceLink
          label={{ text: "Effect", title: "Spell Effect: Success" }}
          target={detailFixture("effects:success").selected}
          onReference={preview.open}
        />
        {preview.destination && <button onClick={preview.close}>Close preview</button>}
      </>
    );
  }
  render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <EffectFlow />
    </ConfigProvider>,
    { wrapper: QueryWrapper },
  );
  const link = screen.getByRole("link", { name: "Preview Spell Effect: Success" });
  fireEvent.pointerOver(link, { pointerType: "mouse", clientX: 12 });
  await screen.findByRole("tooltip");
  fireEvent.click(link);
  await waitFor(() => expect(link).toHaveAttribute("aria-expanded", "true"));
  vi.useFakeTimers();
  try {
    fireEvent.pointerOut(link, { pointerType: "mouse", clientX: 40 });
    fireEvent.pointerOver(link, { pointerType: "mouse", clientX: 12 });
    await act(async () => vi.advanceTimersByTimeAsync(400));
    expect(screen.queryByRole("tooltip")).not.toBeInTheDocument();
  } finally {
    vi.useRealTimers();
  }
  fireEvent.click(screen.getByRole("button", { name: "Close preview" }));
  fireEvent.pointerOut(link, { pointerType: "mouse", clientX: 40 });
  fireEvent.pointerOver(link, { pointerType: "mouse", clientX: 12 });
  await screen.findByRole("tooltip");
});

it("returns focus to the original live trigger after following nested references", () => {
  render(<PreviewFlow />, { wrapper: QueryWrapper });
  const original = screen.getByRole("button", { name: "Original reference" });
  act(() => original.focus());
  fireEvent.click(original);
  expect(original).toHaveAttribute("aria-expanded", "true");
  const follow = screen.getByRole("button", { name: "Follow reference" });
  act(() => follow.focus());
  fireEvent.click(follow);
  expect(original).toHaveAttribute("aria-expanded", "true");
  const close = screen.getByRole("button", { name: "Close preview" });
  act(() => close.focus());
  fireEvent.click(close);
  expect(original).toHaveFocus();
  expect(original).not.toHaveAttribute("aria-expanded");
  expect(
    screen.queryByRole("button", { name: "Close preview" }),
  ).not.toBeInTheDocument();
});

it("returns focus to the original trigger after dismissing a narrow reference drawer", async () => {
  const breakpoint = vi
    .spyOn(Grid, "useBreakpoint")
    .mockReturnValue({ xs: true, md: false });
  function NarrowPreviewFlow() {
    const preview = useRecordPreview();
    return (
      <>
        <button onClick={(event) => preview.open("actors:ghoul", event.currentTarget)}>
          Ghoul reference
        </button>
        <RecordPreviewDrawer preview={preview} />
      </>
    );
  }
  try {
    render(
      <ConfigProvider theme={{ token: { motion: false } }}>
        <NarrowPreviewFlow />
      </ConfigProvider>,
      { wrapper: QueryWrapper },
    );
    const original = screen.getByRole("button", { name: "Ghoul reference" });
    act(() => original.focus());
    fireEvent.click(original);
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: "Ghoul" })).toHaveFocus(),
    );
    const heading = screen.getByRole("heading", { name: "Ghoul" });
    act(() => heading.focus());
    fireEvent.keyDown(heading, { key: "Escape", keyCode: 27 });
    await waitFor(() =>
      expect(
        screen.queryByRole("button", { name: "Close reference preview" }),
      ).not.toBeInTheDocument(),
    );
    expect(original).toHaveFocus();
  } finally {
    breakpoint.mockRestore();
  }
});

it("returns a linked owner after the closing drawer releases focus", async () => {
  const wasDrawerMountedAtReturn = vi.fn(() => drawerHeading.isConnected);
  function LinkedPreviewFlow() {
    const preview = useRecordPreview();
    return (
      <>
        <button
          onClick={(event) =>
            preview.openHelp(
              {
                definition_key: null,
                destination: {
                  kind: "record",
                  navigation: detailFixture("actors:ghoul").selected,
                },
              },
              event.currentTarget,
              undefined,
              wasDrawerMountedAtReturn,
            )
          }
        >
          Open linked reference
        </button>
        <RecordPreviewDrawer preview={preview} />
      </>
    );
  }
  render(
    <ConfigProvider theme={{ token: { motion: false } }}>
      <LinkedPreviewFlow />
    </ConfigProvider>,
    { wrapper: QueryWrapper },
  );
  fireEvent.click(screen.getByRole("button", { name: "Open linked reference" }));
  const drawerHeading = await screen.findByRole("heading", { name: "Ghoul" });
  act(() => drawerHeading.focus());
  fireEvent.keyDown(drawerHeading, { key: "Escape", keyCode: 27 });
  await waitFor(() => expect(wasDrawerMountedAtReturn).toHaveBeenCalledWith("return"));
  expect(wasDrawerMountedAtReturn).toHaveReturnedWith(false);
});

it("bounds inline preview history and restores exact selected copy, landing, source link and scroll before final opener dismissal", () => {
  const { result } = renderHook(
    () => useRecordPreview(undefined, undefined, "inline"),
    {
      wrapper: QueryWrapper,
    },
  );
  const opener = document.createElement("button");
  document.body.append(opener);
  const first = {
    ...detailFixture("actors:ghoul").selected,
    embedded_path: [{ collection: "items", identity: { SnapshotLocal: { index: 7 } } }],
    field: "system.description.value",
    source_fingerprint: "copy-a",
  };
  const host = document.createElement("section");
  host.className = "record-preview-drawer__body";
  const drawer = document.createElement("div");
  drawer.className = "record-preview-drawer";
  const source = document.createElement("a");
  source.href = "/records/rules:next";
  host.append(source);
  drawer.append(host);
  document.body.append(drawer);
  act(() => result.current.open(first.record_key, opener, first, first));
  host.scrollTop = 314;
  act(() => result.current.open("rules:next", source));
  act(() => result.current.readingHistory.onBack());
  expect(result.current.selection).toEqual(first);
  expect(result.current.landing).toEqual(first);
  expect(result.current.readingHistory.restore).toEqual({
    scroll: 314,
    focusHref: "/records/rules:next",
    focusRegion: "body",
  });
  for (let index = 0; index < 30; index++)
    act(() => result.current.open(`rules:${index}`, source));
  for (let index = 0; index < 24; index++)
    act(() => result.current.readingHistory.onBack());
  expect(result.current.destination).toMatchObject({
    kind: "record",
    navigation: { record_key: "rules:5" },
  });
  expect(result.current.readingHistory.canGoBack).toBe(false);
  act(() => result.current.close());
  expect(opener).toHaveFocus();
  expect(result.current.readingHistory.canGoBack).toBe(false);
  drawer.remove();
  opener.remove();
});

it("retains an exact contextual document during canonical refresh, replaces fresh context, and isolates participant/generation changes", async () => {
  const api = await import("../../api/atlasApi");
  const initial = detailFixture("actors:mage", "Fear");
  const fresh = detailFixture("actors:mage", "Updated Fear");
  let finish: (detail: typeof initial) => void = () => {};
  const read = vi
    .spyOn(api, "getEncounterReference")
    .mockResolvedValueOnce(initial)
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    );
  const context = {
    encounterRef: "encounter:one",
    identity: "participant:one",
    generation: "generation:one",
    parentRecordKey: "actors:mage",
    presentation: initial.presentation,
  };
  const { result, rerender } = renderHook((props) => useRecordPreview(props), {
    wrapper: QueryWrapper,
    initialProps: context,
  });
  act(() => result.current.open("actors:mage", undefined, initial.selected));
  await waitFor(() => expect(result.current.detail).toBe(initial));
  rerender({ ...context, presentation: fresh.presentation });
  await waitFor(() => expect(read).toHaveBeenCalledTimes(2));
  expect(result.current.loading).toBe(true);
  expect(result.current.detail).toBe(initial);
  await act(async () => finish(fresh));
  await waitFor(() => expect(result.current.detail).toBe(fresh));
  rerender({ ...context, identity: "participant:two" });
  expect(result.current.detail).toBeUndefined();
  expect(result.current.error?.message).toMatch(/participant has changed/);
  rerender({ ...context, generation: "generation:two" });
  expect(result.current.detail).toBeUndefined();
  expect(result.current.error?.message).toMatch(/reference collection has changed/);
  read.mockRestore();
});

it("closes a retained linked preview on an explicit reading departure to the current href", () => {
  const { result } = renderHook(() => useRecordPreview(), { wrapper: QueryWrapper });
  act(() => result.current.open("actors:ghoul"));
  expect(result.current.destination).toMatchObject({
    kind: "record",
    navigation: { record_key: "actors:ghoul" },
  });
  act(() =>
    atlasRouter.emit({
      type: "onBeforeNavigate",
      fromLocation: atlasRouter.latestLocation,
      toLocation: {
        ...atlasRouter.latestLocation,
        state: {
          ...atlasRouter.latestLocation.state,
          atlasReadingDismissal: "new-search",
        },
      },
      pathChanged: false,
      hrefChanged: false,
      hashChanged: false,
    }),
  );
  expect(result.current.destination).toBeNull();
  expect(result.current.selection).toBeUndefined();
});

it("retains the original owner callback through nested record/help reading and returns only once", () => {
  const { result } = renderHook(() => useRecordPreview(), { wrapper: QueryWrapper });
  const firstOwner = vi.fn();
  const nestedOwner = vi.fn();
  const anchor = document.createElement("a");
  const navigation = detailFixture("rules:first").selected;
  const help = {
    definition_key: null,

    destination: { kind: "record" as const, navigation },
  };
  act(() => result.current.openHelp(help, anchor, undefined, firstOwner));
  act(() =>
    result.current.openHelp(
      {
        ...help,
        destination: {
          kind: "record",
          navigation: { ...navigation, record_key: "rules:second" },
        },
      },
      anchor,
      undefined,
      nestedOwner,
    ),
  );
  act(() => result.current.open("rules:third", anchor));
  act(() => result.current.close());
  act(() => result.current.close());
  expect(firstOwner).toHaveBeenCalledExactlyOnceWith("return");
  expect(nestedOwner).not.toHaveBeenCalled();
});

it("abandons a suspended owner on explicit navigation without resuming or focusing its opener", () => {
  const { result } = renderHook(() => useRecordPreview(), { wrapper: QueryWrapper });
  const finish = vi.fn();
  const anchor = document.createElement("a");
  const focus = vi.spyOn(anchor, "focus");
  const navigation = detailFixture("rules:first").selected;
  act(() =>
    result.current.openHelp(
      {
        definition_key: null,

        destination: { kind: "record", navigation },
      },
      anchor,
      undefined,
      finish,
    ),
  );
  act(() =>
    atlasRouter.emit({
      type: "onBeforeNavigate",
      fromLocation: atlasRouter.latestLocation,
      toLocation: {
        ...atlasRouter.latestLocation,
        state: {
          ...atlasRouter.latestLocation.state,
          atlasReadingDismissal: "leave-owner",
        },
      },
      pathChanged: false,
      hrefChanged: false,
      hashChanged: false,
    }),
  );
  expect(finish).toHaveBeenCalledExactlyOnceWith("navigate");
  expect(focus).not.toHaveBeenCalled();
  expect(result.current.destination).toBeNull();
});

it("keeps mixed trait and record history in the inline reader with exact owned addresses and original opener", async () => {
  const api = await import("../../api/atlasApi");
  const help = {
    definition_key: "trait:agile",

    destination: { kind: "definition" as const, key: "trait:agile" },
  };
  const read = vi.spyOn(api, "getDefinitionDetail").mockResolvedValue({
    definition_key: "trait:agile",
    label: "Agile",
    artifact_generation: "generation-a",
    help,
    content: { body: { kind: "plain", text: "Agile rules." }, references: [] },

    notices: [],

    related_filters: [],
    publications: [],
  });
  const { result } = renderHook(
    () => useRecordPreview(undefined, undefined, "inline"),
    {
      wrapper: QueryWrapper,
    },
  );
  const opener = document.createElement("button");
  document.body.append(opener);
  const selection = {
    ...detailFixture("actors:ghoul").selected,
    spell_rank: 5,
    embedded_path: [{ collection: "items", identity: { SnapshotLocal: { index: 2 } } }],
    source_fingerprint: "verified-source",
  };
  try {
    act(() => result.current.open("actors:ghoul", opener, selection, selection));
    act(() => result.current.openHelp(help, opener, "generation-a"));
    expect(result.current.destination).toEqual(help.destination);
    act(() => result.current.open("rules:condition", opener));
    act(() => result.current.readingHistory.onBack());
    expect(result.current.destination).toEqual(help.destination);
    act(() => result.current.readingHistory.onBack());
    expect(result.current.destination).toMatchObject({
      kind: "record",
      navigation: { record_key: "actors:ghoul" },
    });
    expect(result.current.selection).toEqual(selection);
    expect(result.current.landing).toEqual(selection);
    expect(result.current.readingHistory.canGoBack).toBe(false);
    act(() => result.current.close());
    expect(result.current.destination).toBeNull();
    expect(opener).toHaveFocus();
  } finally {
    opener.remove();
    read.mockRestore();
  }
});

function deferRecord() {
  let resolve!: (data: RecordDetailView) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<RecordDetailView>((success, failure) => {
    resolve = success;
    reject = failure;
  });
  return { promise, resolve, reject };
}

function DrawerFlow() {
  const preview = useRecordPreview();
  return (
    <ConfigProvider theme={{ token: { motion: false } }}>
      <button onClick={(event) => preview.open("rules:first", event.currentTarget)}>
        Read first
      </button>
      <RecordPreviewDrawer
        preview={preview}
        actions={
          preview.detail && (
            <Button onClick={() => preview.open("rules:third")}>Read third</Button>
          )
        }
      />
    </ConfigProvider>
  );
}

it("opens a fast first read with complete content and skips the pending shell", async () => {
  const first = deferRecord();
  vi.mocked(api.getRecordDetail).mockReturnValueOnce(first.promise);
  render(<DrawerFlow />, { wrapper: QueryWrapper });
  const trigger = screen.getByRole("button", { name: "Read first" });
  fireEvent.click(trigger);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(trigger).not.toHaveAttribute("aria-expanded");

  await act(async () =>
    first.resolve(detailFixture("rules:first", "First rule", "rules:second")),
  );
  const drawer = await screen.findByRole("dialog", { name: "First rule" });
  expect(within(drawer).getByRole("link", { name: "Nested Rule" })).toBeVisible();
  expect(trigger).toHaveAttribute("aria-expanded", "true");
  expect(within(drawer).queryByRole("status")).toBeNull();
});

it("shows visible progress at the first opening threshold and opens no Drawer after a pre-open Escape", async () => {
  const abandoned = deferRecord();
  const slow = deferRecord();
  vi.mocked(api.getRecordDetail)
    .mockReturnValueOnce(abandoned.promise)
    .mockReturnValueOnce(slow.promise);
  vi.useFakeTimers();
  try {
    render(<DrawerFlow />, { wrapper: QueryWrapper });
    const trigger = screen.getByRole("button", { name: "Read first" });
    act(() => trigger.focus());
    fireEvent.click(trigger);
    fireEvent.keyDown(trigger, { key: "Escape" });
    await act(async () => {
      abandoned.resolve(detailFixture("rules:first", "Abandoned"));
      await vi.advanceTimersByTimeAsync(600);
    });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(trigger).toHaveFocus();

    fireEvent.click(trigger);
    await act(async () => vi.advanceTimersByTimeAsync(499));
    expect(screen.queryByRole("dialog")).toBeNull();
    await act(async () => vi.advanceTimersByTimeAsync(1));
    const drawer = screen.getByRole("dialog", { name: "Reference" });
    expect(within(drawer).getByText("Loading record…")).toBeVisible();

    await act(async () => {
      slow.resolve(detailFixture("rules:first", "Slow rule"));
      await vi.advanceTimersByTimeAsync(30);
    });
    expect(screen.getByRole("dialog", { name: "Slow rule" })).toBe(drawer);
    expect(within(drawer).queryByText("Loading record…")).toBeNull();
  } finally {
    vi.useRealTimers();
  }
});

it("keeps the visible document and its destinations while a nested read is pending, then restores them with Back after failure", async () => {
  const second = deferRecord();
  vi.mocked(api.getRecordDetail).mockImplementation(({ record_key: key }) =>
    key === "rules:first"
      ? Promise.resolve(detailFixture(key, "First rule", "rules:second"))
      : second.promise,
  );
  render(<DrawerFlow />, { wrapper: QueryWrapper });
  fireEvent.click(screen.getByRole("button", { name: "Read first" }));
  const drawer = await screen.findByRole("dialog", { name: "First rule" });
  const nested = within(drawer).getByRole("link", { name: "Nested Rule" });
  act(() => nested.focus());
  fireEvent.click(nested);
  expect(nested).toHaveFocus();
  expect(
    within(drawer).getByRole("link", { name: "Open reference full page" }),
  ).toHaveAttribute("href", "/records/rules:first");
  expect(within(drawer).getByRole("button", { name: "Read third" })).toBeDisabled();
  expect(within(drawer).queryByRole("button", { name: "Back" })).toBeNull();
  const status = await within(drawer).findByRole("status", {
    name: "Loading linked reference…",
  });
  expect(status).toBeVisible();
  expect(screen.getByRole("dialog", { name: "First rule" })).toBe(drawer);
  await act(async () => second.reject(new Error("Read failed")));
  expect(await within(drawer).findByText("Unable to load this record")).toBeVisible();
  expect(within(drawer).getByRole("button", { name: "Retry" })).toBeVisible();
  expect(
    within(drawer).getByRole("link", { name: "Open reference full page" }),
  ).toHaveAttribute("href", "/records/rules:second");
  fireEvent.click(within(drawer).getByRole("button", { name: "Back" }));
  expect(
    await within(drawer).findByRole("link", { name: "Nested Rule" }),
  ).toHaveFocus();
});

it("abandons a hidden first read when its collection owner changes", async () => {
  const pending = deferRecord();
  vi.mocked(api.getRecordDetail).mockReturnValueOnce(pending.promise);
  const { result, rerender } = renderHook(
    ({ generation }) => useRecordPreview(undefined, generation),
    { initialProps: { generation: "test-generation" }, wrapper: QueryWrapper },
  );
  act(() => result.current.open("rules:first"));
  expect(result.current.showDrawer).toBe(false);
  rerender({ generation: "new-generation" });
  expect(result.current.destination).toBeNull();
  await act(async () => pending.resolve(detailFixture("rules:first", "Old rule")));
  expect(result.current.showDrawer).toBe(false);
});

it("does not promote an unresolved first read or nested read during exit", async () => {
  const first = deferRecord();
  const second = deferRecord();
  vi.mocked(api.getRecordDetail)
    .mockReturnValueOnce(first.promise)
    .mockResolvedValueOnce(detailFixture("rules:first", "First rule"))
    .mockReturnValueOnce(second.promise);
  vi.useFakeTimers();
  try {
    const { result } = renderHook(() => useRecordPreview(), { wrapper: QueryWrapper });
    act(() => result.current.open("rules:first"));
    await act(async () => vi.advanceTimersByTimeAsync(500));
    expect(result.current.openingStatus).toBe(true);
    act(() => result.current.startClosing());
    await act(async () => {
      first.resolve(detailFixture("rules:first", "Exited first rule"));
      await vi.advanceTimersByTimeAsync(30);
    });
    expect(result.current.openingStatus).toBe(true);
    expect(result.current.detail).toBeUndefined();

    act(() => result.current.close());
    act(() => result.current.open("rules:first"));
    await act(async () => vi.advanceTimersByTimeAsync(30));
    expect(result.current.detail?.record.title).toBe("First rule");
    act(() => result.current.open("rules:second"));
    expect(result.current.navigationPending).toBe(true);
    act(() => result.current.startClosing());
    await act(async () => {
      second.resolve(detailFixture("rules:second", "Exited second rule"));
      await vi.advanceTimersByTimeAsync(30);
    });
    expect(result.current.detail?.record.title).toBe("First rule");
    expect(result.current.readingHistory.canGoBack).toBe(false);
  } finally {
    vi.useRealTimers();
  }
});

it("promotes a successful nested record and cancels a pending definition when Back is pressed", async () => {
  const second = deferRecord();
  const anchor = document.createElement("a");
  const help = {
    definition_key: "trait:agile",
    destination: { kind: "definition" as const, key: "trait:agile" },
  };
  const definition = {
    definition_key: "trait:agile",
    label: "Agile",
    artifact_generation: "test-generation",
    help,
    content: { body: { kind: "plain" as const, text: "Agile rules." }, references: [] },
    notices: [],
    related_filters: [],
    publications: [],
  };
  let finish!: (value: typeof definition) => void;
  const readDefinition = vi
    .spyOn(api, "getDefinitionDetail")
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    )
    .mockResolvedValue(definition);
  vi.mocked(api.getRecordDetail)
    .mockResolvedValueOnce(detailFixture("rules:first", "First rule"))
    .mockReturnValueOnce(second.promise);
  const { result } = renderHook(() => useRecordPreview(), { wrapper: QueryWrapper });
  act(() => result.current.open("rules:first"));
  await waitFor(() => expect(result.current.detail?.record.title).toBe("First rule"));
  act(() => result.current.open("rules:second"));
  expect(result.current.detail?.record.title).toBe("First rule");
  await act(async () => second.resolve(detailFixture("rules:second", "Second rule")));
  await waitFor(() => expect(result.current.detail?.record.title).toBe("Second rule"));

  act(() => result.current.openHelp(help, anchor, "test-generation"));
  expect(result.current.navigationPending).toBe(true);
  act(() => result.current.readingHistory.onBack());
  expect(result.current.detail?.record.title).toBe("Second rule");
  expect(result.current.readingHistory.canGoBack).toBe(true);
  expect(result.current.navigationPending).toBe(false);
  await act(async () => finish(definition));
  expect(result.current.definition).toBeUndefined();

  act(() => result.current.openHelp(help, anchor, "test-generation"));
  await waitFor(() => expect(result.current.definition?.label).toBe("Agile"));
  expect(result.current.destination).toEqual(help.destination);
  expect(readDefinition).toHaveBeenCalledTimes(2);
});

it("drops retired Back history if a nested target reports a changed collection", async () => {
  const changed = new api.AtlasApiError(409, "The reference collection changed.", {
    code: "artifact_generation_changed",
    message: "The reference collection changed.",
    recoverable_action: "refresh_results",
  });
  vi.mocked(api.getRecordDetail)
    .mockResolvedValueOnce(detailFixture("rules:first", "First rule"))
    .mockResolvedValueOnce(detailFixture("rules:second", "Second rule"))
    .mockRejectedValueOnce(changed);
  const { result } = renderHook(() => useRecordPreview(), { wrapper: QueryWrapper });
  act(() => result.current.open("rules:first"));
  await waitFor(() => expect(result.current.detail?.record.title).toBe("First rule"));
  act(() => result.current.open("rules:second"));
  await waitFor(() => expect(result.current.detail?.record.title).toBe("Second rule"));
  expect(result.current.readingHistory.canGoBack).toBe(true);
  act(() => result.current.open("rules:third"));
  await waitFor(() => expect(result.current.error).toBe(changed));
  expect(result.current.detail).toBeUndefined();
  expect(result.current.retryLabel).toBe("Refresh record");
  expect(result.current.readingHistory.canGoBack).toBe(false);
});

it("keeps only the latest nested read and a rank change cancels it", async () => {
  const second = deferRecord();
  const third = deferRecord();
  const first = detailFixture("spells:first", "First spell");
  vi.mocked(api.getRecordDetail).mockImplementation((request) => {
    const key = request.record_key;
    if (key === "rules:second") return second.promise;
    if (key === "rules:third") return third.promise;
    return Promise.resolve({
      ...first,
      selected: { ...first.selected, spell_rank: request?.spell_rank ?? undefined },
    });
  });
  const { result } = renderHook(() => useRecordPreview(), { wrapper: QueryWrapper });
  act(() => result.current.open(first.record.record_key));
  await waitFor(() => expect(result.current.detail?.record.title).toBe("First spell"));
  act(() => result.current.open("rules:second"));
  act(() => result.current.open("rules:third"));
  await act(async () => second.resolve(detailFixture("rules:second", "Second rule")));
  expect(result.current.detail?.record.title).toBe("First spell");
  expect(result.current.navigationPending).toBe(true);
  act(() => result.current.changeRank(4));
  await waitFor(() => expect(result.current.detail?.selected.spell_rank).toBe(4));
  await act(async () => third.resolve(detailFixture("rules:third", "Third rule")));
  expect(result.current.detail?.record.title).toBe("First spell");
  expect(result.current.navigationPending).toBe(false);
  expect(result.current.readingHistory.canGoBack).toBe(false);
});
