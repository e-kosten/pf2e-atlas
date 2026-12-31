import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { deferred } from "../test/deferred";
import { readinessFixture } from "../test/fixtures";
import { RouterTestContext } from "../test/router";
import { PartiesWorkspace } from "../features/parties/PartiesPage";
import { DesktopTabContext } from "./DesktopTabContext";
import { createDesktopTabHistory } from "./desktopTabHistory";
import { createAtlasRouter } from "./router";
import { DesktopTabs } from "./DesktopTabs";
import { ReferencePreviews } from "./ReferencePreviews";

const createParty = vi.hoisted(() => vi.fn());
const party = { party_key: "party", name: "Campaign", revision: 1, members: [] };
vi.mock("../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../api/atlasApi")>()),
  getReadiness: async () => readinessFixture(),
  verifyBackendCompatibility: async () => true,
  getCharacters: async () => ({ characters: [] }),
  getParties: async () => ({ parties: [{ ...party, member_count: 0 }] }),
  getParty: async () => party,
  createParty,
}));

const ipc = vi.fn().mockResolvedValue(undefined);
beforeEach(() => {
  vi.spyOn(window, "scrollTo").mockImplementation(() => {});
  vi.stubGlobal("__ATLAS_DESKTOP_SETUP__", {
    token: "party-history",
    historyNavigation: "windows",
  });
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke: ipc });
});
afterEach(() => {
  createParty.mockReset();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

function start(path = "/characters") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  render(
    <QueryClientProvider client={client}>
      <ReferencePreviews>
        <DesktopTabs initialHref={path} />
      </ReferencePreviews>
    </QueryClientProvider>,
  );
}

const button = (name: string) => screen.getByRole("button", { name });
const confirmDraft = () => screen.findByRole("dialog", { name: "Discard new party?" });
const characters = () => screen.findByRole("heading", { name: "Characters" });
const historyKey = (key: "ArrowLeft" | "ArrowRight") =>
  fireEvent.keyDown(window, { key, altKey: true });

function command(detail: unknown) {
  act(() => {
    window.dispatchEvent(new CustomEvent("atlas-windows-tab-command", { detail }));
  });
}

async function visit(name: string) {
  if (!screen.queryByRole("menu", { name: "Characters" }))
    fireEvent.click(button("Characters"));
  fireEvent.click(await screen.findByRole("link", { name }));
}
async function draft(value = "Keep this party draft") {
  fireEvent.click(await screen.findByRole("button", { name: "New party" }));
  const input = await screen.findByRole("textbox", { name: /Party name/ });
  if (value) fireEvent.change(input, { target: { value } });
  return input;
}

async function pending() {
  const write = deferred<{ party_key: string }>();
  createParty.mockReturnValueOnce(write.promise);
  fireEvent.click(button("Create party"));
  await waitFor(() => expect(createParty).toHaveBeenCalledOnce());
  return write;
}

it("keeps a new party on Forward and discards it only on a fresh Back", async () => {
  start();
  await characters();
  command({ kind: "open", href: "/parties", foreground: false });
  expect(await screen.findByRole("tab", { name: "Parties" })).toHaveAttribute(
    "aria-selected",
    "false",
  );
  await visit("Parties");
  await screen.findByRole("heading", { name: "Parties" });
  await visit("All characters");
  await characters();
  historyKey("ArrowLeft");
  const input = await draft();
  historyKey("ArrowRight");
  const question = await confirmDraft();
  historyKey("ArrowLeft");
  fireEvent.click(within(question).getByRole("button", { name: "Keep editing" }));
  await waitFor(() => expect(question).not.toBeVisible());
  expect(input).toHaveValue("Keep this party draft");
  historyKey("ArrowLeft");
  fireEvent.click(
    within(await confirmDraft()).getByRole("button", { name: "Discard" }),
  );
  await characters();
  expect(button("Back")).toBeDisabled();
  expect(button("Forward")).toBeEnabled();
  expect(createParty).not.toHaveBeenCalled();
});

it("waits for one save and honors the requested Back instead of opening the new roster", async () => {
  start();
  await characters();
  await visit("Parties");
  const input = await draft();
  const write = await pending();
  historyKey("ArrowLeft");
  await act(async () => {});
  expect(input).toBeVisible();
  expect(screen.queryByText("Discard new party?")).toBeNull();
  write.resolve(party);
  await characters();
  expect(createParty).toHaveBeenCalledOnce();
});

it("closes the form between party pages only after a confirmed traversal", async () => {
  start("/parties");
  fireEvent.click(await screen.findByRole("link", { name: /Campaign/ }));
  await screen.findByRole("heading", { name: "Campaign" });
  const input = await draft();
  fireEvent.click(button("Back"));
  const question = await confirmDraft();
  fireEvent.click(within(question).getByRole("button", { name: "Discard" }));
  await waitFor(() => expect(input).not.toBeInTheDocument());
  expect(button("Back")).toBeDisabled();
  const clean = await draft("");
  expect(clean).toHaveValue("");
  fireEvent.click(button("Forward"));
  await screen.findByRole("heading", { name: "Campaign" });
  await waitFor(() => expect(clean).not.toBeInTheDocument());
  expect(createParty).not.toHaveBeenCalled();
});

it("keeps local dismissal separate from menu traversal and exit checks", async () => {
  start();
  await characters();
  await visit("Parties");
  const input = await draft();
  const { snapshot } = ipc.mock.calls
    .filter(([name]) => name === "desktop_tabs_state")
    .slice(-1)[0][1];
  const back = (activation: number) =>
    command({ kind: "history", tab: snapshot.active, activation, direction: "back" });
  const confirm = vi.spyOn(window, "confirm").mockReturnValue(false);
  command({ kind: "close-tab" });
  command({ kind: "close-window" });
  expect(confirm).toHaveBeenCalledTimes(2);
  command({ kind: "check-exit", id: 1 });
  expect(ipc).toHaveBeenCalledWith(
    "desktop_tabs_exit_status",
    expect.objectContaining({ dirty: true, pending: false }),
  );
  back(snapshot.activation + 1);
  await act(async () => {});
  expect(screen.queryByText("Discard new party?")).toBeNull();
  fireEvent.click(button("Cancel"));
  await screen.findByText("Discard this draft?");
  historyKey("ArrowLeft");
  await act(async () => {});
  expect(screen.queryByText("Discard new party?")).toBeNull();
  fireEvent.click(button("Keep editing"));
  expect(input).toHaveValue("Keep this party draft");
  back(snapshot.activation);
  fireEvent.click(
    within(await confirmDraft()).getByRole("button", { name: "Discard" }),
  );
  await characters();
});

it("retains the draft across same-page entries and cancels a superseded prompt", async () => {
  const history = createDesktopTabHistory("/characters");
  history.push("/parties");
  history.push("/parties#directory");
  const router = createAtlasRouter(history);
  render(
    <QueryClientProvider client={new QueryClient()}>
      <RouterTestContext router={router}>
        <DesktopTabContext.Provider
          value={{
            id: "party",
            active: true,
            activation: 1,
            panel: () => document.body,
            title: vi.fn(),
            theme: vi.fn(),
            guard: () => () => {},
          }}
        >
          <PartiesWorkspace>{null}</PartiesWorkspace>
        </DesktopTabContext.Provider>
      </RouterTestContext>
    </QueryClientProvider>,
  );
  const input = await draft();
  await act(async () => history.back());
  expect(history.location.href).toBe("/parties");
  expect(input).toHaveValue("Keep this party draft");
  await act(async () => history.back());
  const question = await confirmDraft();
  await act(async () => history.replace("/parties#updated"));
  await waitFor(() => expect(question).not.toBeVisible());
  expect(input).toHaveValue("Keep this party draft");
  expect(history.location.href).toBe("/parties#updated");
  await act(async () => history.back());
  fireEvent.click(
    within(await confirmDraft()).getByRole("button", { name: "Keep editing" }),
  );
  expect(history.location.href).toBe("/parties#updated");
});

it("still protects a dirty Rename party form without a route resolver", async () => {
  start();
  await characters();
  await visit("Parties");
  fireEvent.click(await screen.findByRole("link", { name: /Campaign/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Party actions" }));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Rename party" }));
  const input = await screen.findByRole("textbox", { name: /Party name/ });
  fireEvent.change(input, { target: { value: "New campaign" } });
  await waitFor(() => expect(button("Rename")).toBeEnabled());
  await act(async () => {
    historyKey("ArrowLeft");
  });
  expect(screen.getByRole("heading", { name: "Campaign" })).toBeVisible();
  expect(input).toHaveValue("New campaign");
  expect(button("Forward")).toBeDisabled();
});

it("lets the user keep a failed draft and retry the write without stale Back", async () => {
  start();
  await characters();
  await visit("Parties");
  const input = await draft();
  const write = await pending();
  command({ kind: "check-exit", id: 2 });
  expect(ipc).toHaveBeenCalledWith(
    "desktop_tabs_exit_status",
    expect.objectContaining({ pending: true }),
  );
  const alert = vi.spyOn(window, "alert").mockImplementation(() => {});
  command({ kind: "close-tab" });
  command({ kind: "close-window" });
  expect(alert).toHaveBeenCalledTimes(2);
  historyKey("ArrowLeft");
  await act(async () => {});
  write.reject(new Error("Unavailable"));
  fireEvent.click(
    within(await confirmDraft()).getByRole("button", { name: "Keep editing" }),
  );
  expect(await screen.findByText("Party could not be saved")).toBeVisible();
  expect(input).toHaveValue("Keep this party draft");
  createParty.mockResolvedValueOnce(party);
  fireEvent.click(await screen.findByRole("button", { name: /Create party/ }));
  await screen.findByRole("heading", { name: "Campaign" });
  expect(createParty).toHaveBeenCalledTimes(2);
});

it.each(["prompt", "success", "failure"])(
  "cancels stale requests after switching tabs during %s",
  async (stage) => {
    start();
    await characters();
    command({ kind: "open", href: "/characters", foreground: false });
    await visit("Parties");
    const input = await draft();
    const write = stage === "prompt" ? null : await pending();
    historyKey("ArrowLeft");
    if (!write) await confirmDraft();
    else await act(async () => {});
    fireEvent.keyDown(window, { key: "Tab", ctrlKey: true });
    await characters();
    fireEvent.keyDown(window, { key: "Tab", ctrlKey: true });
    await screen.findByRole("heading", { name: "Parties" });
    if (stage === "success") {
      write!.resolve(party);
      await waitFor(() => expect(input).not.toBeInTheDocument());
      expect(await screen.findByText("Select a party")).toBeVisible();
      expect(createParty).toHaveBeenCalledOnce();
      return;
    }
    if (write) {
      write.reject(new Error("Unavailable"));
      await screen.findByText("Party could not be saved");
    }
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Discard new party?" })).toBeNull(),
    );
    expect(input).toHaveValue("Keep this party draft");
    historyKey("ArrowLeft");
    fireEvent.click(
      within(await confirmDraft()).getByRole("button", { name: "Discard" }),
    );
    await characters();
  },
);
