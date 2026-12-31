import { deferred } from "../../test/deferred";
import { AtlasConnectionError } from "../../api/availability";
import { AtlasCompatibilityError } from "../../api/compatibility";
import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { EncounterActorReading } from "./EncounterActorReading";
import { AtlasApiError } from "../../api/atlasApi";
import { actorFixture, detailFixture, numberFact } from "../../test/fixtures";
import type {
  EmbeddedReadingBatchView,
  RecordPresentationView,
} from "../../generated/atlas";
import type { EmbeddedReadingContext } from "../../shared/records/EmbeddedAbilityReading";
const api = vi.hoisted(() => ({
  getEmbeddedReading: vi.fn(),
  getEncounterEmbeddedReading: vi.fn(),
}));
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  ...api,
}));
const reading: EmbeddedReadingContext = {
  generation: "generation-a",
  parent: {
    record_key: "hazards:pillar",
    embedded_path: [],
    field: null,
    passage: null,
    source_fingerprint: null,
  },
};
function batch(context = reading): EmbeddedReadingBatchView {
  return {
    artifact_generation: context.generation,
    parent: context.parent,
    availability: "value",
    total: 1,
    start: 0,
    end: 1,
    previous: null,
    next: null,
    entries: [
      {
        navigation: context.parent,
        relationships: [],
        content: [
          {
            locator: {
              record: context.parent.record_key,
              embedded_path: [],
              field: "/system/details/routine",
            },
            role: "routine",
            source_fingerprint: null,
            body: { kind: "plain", text: "Three authored strikes" },
          },
        ],
      },
    ],
  };
}
function presentation(): RecordPresentationView {
  return {
    ...detailFixture(reading.parent.record_key, "Pillar").presentation,
    body: {
      kind: "hazard",
      value: {
        actor: actorFixture(),
        complex: { state: "value", value: true },
        stealth: numberFact(12),
        hardness: numberFact(5),
        detection_dc: { state: "not_applicable", value: null, adjustment: null },
        broken_threshold: { state: "not_applicable", value: null, adjustment: null },
        defense_block: { state: "value", value: true },
        show_saves: true,
      },
    },
  };
}
function setup() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const renderReading = (context = reading, value = presentation()) => (
    <QueryClientProvider client={client}>
      <EncounterActorReading
        presentation={value}
        reading={context}
        actorEncounter={{
          participantKey: "pillar",
          durability: <input aria-label="Current HP" defaultValue="55" />,
          conditions: null,
        }}
        encounter
        hideIdentity
        onReference={vi.fn()}
      />
    </QueryClientProvider>
  );
  return { client, renderReading };
}
beforeEach(() => {
  api.getEmbeddedReading.mockReset();
  api.getEncounterEmbeddedReading.mockReset();
});
it("adds authored rules without replacing runtime controls or fetching again on value edits", async () => {
  const load = deferred<EmbeddedReadingBatchView>();
  api.getEmbeddedReading.mockReturnValueOnce(load.promise);
  const { renderReading } = setup();
  const { rerender } = render(renderReading());
  const hp = screen.getByRole("textbox", { name: "Current HP" });
  hp.focus();
  fireEvent.change(hp, { target: { value: "51" } });
  await act(async () => load.resolve(batch()));
  expect(await screen.findByText("Three authored strikes")).toBeVisible();
  expect(screen.getByRole("textbox", { name: "Current HP" })).toBe(hp);
  expect(hp).toHaveFocus();
  expect(hp).toHaveValue("51");
  const updated = presentation();
  if (updated.body.kind === "hazard")
    updated.body.value.actor.armor_class = numberFact(42);
  rerender(renderReading(reading, updated));
  expect(screen.getByRole("textbox", { name: "Current HP" })).toBe(hp);
  expect(api.getEmbeddedReading).toHaveBeenCalledExactlyOnceWith(
    {
      selection: { kind: "actor_content" },
      parent: { record_key: "hazards:pillar" },
      artifact_generation: "generation-a",
    },
    expect.any(AbortSignal),
  );
});
it("keeps failures local and retries; retains same-generation text after a failed refresh", async () => {
  api.getEmbeddedReading.mockRejectedValueOnce(new Error("offline"));
  const { client, renderReading } = setup();
  render(renderReading());
  expect(await screen.findByText("Rules text unavailable.")).toBeVisible();
  expect(screen.getByRole("textbox", { name: "Current HP" })).toBeEnabled();
  api.getEmbeddedReading.mockResolvedValueOnce(batch());
  fireEvent.click(screen.getByRole("button", { name: "Retry" }));
  expect(await screen.findByText("Three authored strikes")).toBeVisible();
  api.getEmbeddedReading.mockRejectedValueOnce(new Error("reconnecting"));
  await act(async () => {
    await client.refetchQueries({ queryKey: ["embedded-reading"] });
  });
  expect(
    await screen.findByText("Could not update rules text. Previous text shown."),
  ).toBeVisible();
  expect(screen.getByText("Three authored strikes")).toBeVisible();
});
it("drops stale-generation content and offers the parent reload", async () => {
  api.getEmbeddedReading.mockResolvedValueOnce(batch());
  const { client, renderReading } = setup();
  const reloadParent = vi.fn();
  render(renderReading({ ...reading, reloadParent }));
  expect(await screen.findByText("Three authored strikes")).toBeVisible();
  api.getEmbeddedReading.mockRejectedValue(
    new AtlasApiError(409, "Changed", {
      code: "artifact_generation_changed",
      message: "Changed",
    }),
  );
  await act(async () => {
    await client.refetchQueries({ queryKey: ["embedded-reading"] });
  });
  await waitFor(() =>
    expect(screen.queryByText("Three authored strikes")).not.toBeInTheDocument(),
  );
  fireEvent.click(screen.getByRole("button", { name: "Reload encounter" }));
  expect(reloadParent).toHaveBeenCalledOnce();
  expect(screen.getByRole("textbox", { name: "Current HP" })).toBeEnabled();
});
it("does not lend text across different actor identities or generations", async () => {
  api.getEmbeddedReading
    .mockResolvedValueOnce(batch())
    .mockImplementation(() => new Promise(() => {}));
  const { renderReading } = setup();
  const { rerender } = render(renderReading());
  expect(await screen.findByText("Three authored strikes")).toBeVisible();
  rerender(
    renderReading({
      ...reading,
      parent: { ...reading.parent, record_key: "hazards:other" },
    }),
  );
  expect(screen.queryByText("Three authored strikes")).not.toBeInTheDocument();
  expect(api.getEmbeddedReading).toHaveBeenLastCalledWith(
    expect.objectContaining({
      parent: { record_key: "hazards:other" },
      artifact_generation: "generation-a",
    }),
    expect.any(AbortSignal),
  );
  rerender(renderReading({ ...reading, generation: "generation-b" }));
  expect(api.getEmbeddedReading).toHaveBeenLastCalledWith(
    expect.objectContaining({
      parent: { record_key: "hazards:pillar" },
      artifact_generation: "generation-b",
    }),
    expect.any(AbortSignal),
  );
  expect(screen.queryByText("Three authored strikes")).not.toBeInTheDocument();
});

it("drops explicitly retired root text while its replacement is pending", async () => {
  api.getEmbeddedReading
    .mockResolvedValueOnce(batch())
    .mockImplementation(() => new Promise(() => {}));
  const { client, renderReading } = setup();
  render(renderReading());
  expect(await screen.findByText("Three authored strikes")).toBeVisible();
  await act(async () => {
    client.removeQueries({ queryKey: ["embedded-reading"] });
  });
  await waitFor(() =>
    expect(screen.queryByText("Three authored strikes")).not.toBeInTheDocument(),
  );
  expect(screen.getByRole("textbox", { name: "Current HP" })).toBeEnabled();
});

it.each([
  new AtlasConnectionError(false, "private connection detail"),
  new AtlasCompatibilityError("old contract"),
  new AtlasApiError(503, "private schema detail", {
    code: "artifact_not_ready",
    message: "private schema detail",
  }),
])(
  "leaves a shared rules-text failure to the shell while keeping runtime controls usable ($name)",
  async (error) => {
    api.getEmbeddedReading.mockRejectedValue(error);
    const { client, renderReading } = setup();
    render(renderReading());
    await waitFor(() => expect(api.getEmbeddedReading).toHaveBeenCalledOnce());
    await waitFor(() => expect(client.isFetching()).toBe(0));
    expect(
      screen.queryByText(/private (connection|schema) detail|old contract/),
    ).toBeNull();
    expect(screen.queryByText("Rules text unavailable.")).toBeNull();
    expect(screen.queryByRole("button", { name: "Retry" })).toBeNull();
    expect(screen.getByRole("textbox", { name: "Current HP" })).toBeEnabled();
  },
);

it("uses the matching encounter DC and keeps printed rules and focus during a failed refresh", async () => {
  const atRevision = (revision: number): EmbeddedReadingContext => ({
    ...reading,
    encounter: { encounterRef: "encounter", participantKey: "pillar", revision },
  });
  const current = batch(atRevision(4));
  current.entries[0].content[0].body = {
    kind: "html",
    html: '<p>On entry, attempt a <span data-atlas-interaction="0">DC 28 basic Will save</span>.</p>',
    inclusions: [],
    controls: [
      {
        ordinal: 0,
        control: {
          kind: "check",
          statistic: "will",
          options: { dc: "28" },
          inline_dc: {
            label: "DC 26 basic Will save",
            values: [{ alternative: 0, printed: 28, effective: 26 }],
            modifiers: [
              {
                source: "frightened",
                label: "Frightened",
                value: -2,
                modifier_type: "status",
              },
            ],
          },
        },
      },
    ],
  };
  api.getEncounterEmbeddedReading.mockResolvedValueOnce(current);
  const refresh = deferred<EmbeddedReadingBatchView>();
  api.getEncounterEmbeddedReading.mockReturnValueOnce(refresh.promise);
  const { renderReading } = setup();
  const { rerender } = render(renderReading(atRevision(4)));
  const check = await screen.findByRole("button", {
    name: "Check details: DC 26 basic Will save",
  });
  fireEvent.click(check);
  expect(check).toHaveAttribute("aria-expanded", "true");
  expect(await screen.findByText("Frightened −2")).toBeInTheDocument();
  fireEvent.click(check);
  check.focus();
  rerender(renderReading(atRevision(5)));
  expect(
    screen.getByRole("button", { name: "Check details: DC 28 basic Will save" }),
  ).toBe(check);
  expect(screen.queryByText("DC 26 basic Will save")).not.toBeInTheDocument();
  expect(check).toHaveFocus();
  await waitFor(() =>
    expect(api.getEncounterEmbeddedReading).toHaveBeenLastCalledWith(
      "encounter",
      "pillar",
      expect.objectContaining({ expected_encounter_revision: 5 }),
      expect.any(AbortSignal),
    ),
  );
  await act(async () => refresh.reject(new Error("Read failed")));
  expect(
    await screen.findByText("Could not update rules text. Previous text shown."),
  ).toBeVisible();
  expect(
    screen.getByRole("button", { name: "Check details: DC 28 basic Will save" }),
  ).toBe(check);
  expect(check).toHaveFocus();
});
