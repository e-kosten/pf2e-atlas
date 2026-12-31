import { renderWithAtlas as render } from "../../test/render";
import { createMemoryHistory } from "@tanstack/react-router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  act,
  cleanup,
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { ConfigProvider, Grid } from "antd";
import { StrictMode } from "react";
import {
  getDefinitionDetail,
  getEmbeddedReading,
  getRecordDetail,
} from "../../api/atlasApi";
import type {
  DefinitionDetailView,
  EmbeddedReadingBatchView,
} from "../../generated/atlas";
import { createAtlasRouter } from "../../app/router";
import { RouterTestContext } from "../../test/router";
import { SearchProfileProvider } from "../../test/SearchProfileProvider";
import {
  activityFixture,
  actorFixture,
  detailFixture,
  knownFact,
} from "../../test/fixtures";
import { RecordPreviewDrawer } from "./RecordPreviewDrawer";
import { useRecordReadingVisit } from "./recordExploreLocation";
import { useRecordPreview } from "./useRecordPreview";

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getRecordDetail: vi.fn(),
  getEmbeddedReading: vi.fn(),
  getDefinitionDetail: vi.fn(),
}));

it.each([
  ["desktop", "strike", "landed"],
  ["narrow", "strike", "landed"],
  ["desktop", "ability", "landed"],
  ["narrow", "ability", "landed"],
  ["desktop", "ability", "selected"],
  ["narrow", "ability", "selected"],
] as const)(
  "restores %s history after the %s mounts in %s reading, retaining position and final opener",
  async (host, kind, reading) => {
    vi.spyOn(Grid, "useBreakpoint").mockReturnValue({
      md: host === "desktop",
      xs: host === "narrow",
    });
    const activity = {
      ...activityFixture("Jaws", "actors:ghoul"),
      kind,
      family: kind === "ability" ? "action" : "melee",
      ability_group: kind === "ability" ? ("primary" as const) : null,
    };
    const parent = detailFixture(
      "actors:ghoul",
      "Ghoul",
      kind === "strike" ? "rules:linked" : undefined,
    );
    parent.presentation.body = {
      kind: "creature",
      value: { ...actorFixture(), activities: knownFact([activity]) },
    };
    const content = detailFixture("actors:ghoul", "Ghoul", "rules:linked");
    if (reading === "selected") {
      parent.selected = activity.navigation;
      parent.relationships = content.relationships;
      parent.presentation = {
        ...detailFixture("actors:ghoul", "Jaws", "rules:linked").presentation,
        body: { kind: "activity", value: activity },
      };
    }
    const batch: EmbeddedReadingBatchView = {
      artifact_generation: parent.artifact_generation,
      parent: parent.selected,
      availability: "value",
      total: 1,
      start: 0,
      end: 1,
      previous: null,
      next: null,
      entries: [
        {
          navigation: activity.navigation,
          content: content.presentation.content,
          relationships: content.relationships,
        },
      ],
    };
    const getDetail = vi.mocked(getRecordDetail);
    const getAbilities = vi.mocked(getEmbeddedReading);
    getDetail.mockReset();
    getAbilities.mockReset();
    getDetail.mockImplementation(({ record_key: key }) =>
      Promise.resolve(
        key === "actors:ghoul" ? parent : detailFixture(key, "Linked rule"),
      ),
    );
    getAbilities.mockResolvedValue(batch);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    function Flow() {
      const preview = useRecordPreview();
      return (
        <>
          <button
            onClick={(event) =>
              preview.open(
                parent.record.record_key,
                event.currentTarget,
                parent.selected,
                reading === "landed" ? activity.navigation : undefined,
              )
            }
          >
            Open landed parent
          </button>
          <RecordPreviewDrawer preview={preview} />
        </>
      );
    }
    const selector = ".record-preview-drawer__body";
    const root = document.documentElement;
    const priorOuterScroll = root.scrollTop;
    root.scrollTop = 0;
    // The scrolling library discovers ancestors by dimensions before measuring
    // their rectangles, so provide geometry from the instant each host mounts.
    for (const [property, value] of Object.entries({
      clientHeight: 300,
      offsetHeight: 300,
      scrollHeight: 3000,
      clientWidth: 500,
      offsetWidth: 500,
      scrollWidth: 500,
    }) as Array<
      [
        (
          | "clientHeight"
          | "offsetHeight"
          | "scrollHeight"
          | "clientWidth"
          | "offsetWidth"
          | "scrollWidth"
        ),
        number,
      ]
    >) {
      const original =
        Object.getOwnPropertyDescriptor(HTMLElement.prototype, property)?.get ??
        Object.getOwnPropertyDescriptor(Element.prototype, property)!.get!;
      vi.spyOn(HTMLElement.prototype, property, "get").mockImplementation(function (
        this: HTMLElement,
      ) {
        if (!this.matches(selector)) return original.call(this);
        this.style.overflowY = "auto";
        this.style.overflowX = "auto";
        this.style.border = "0px solid transparent";
        return value;
      });
    }
    const originalRect = HTMLElement.prototype.getBoundingClientRect;
    // The desktop host mounts only with ready content. Install jsdom dimensions
    // on its first layout measurement, before the real landing effect runs.
    vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(
      function (this: HTMLElement) {
        const scroll = document.querySelector<HTMLElement>(selector);
        if (scroll && this === scroll) return new DOMRect(0, 50, 500, 300);
        if (scroll?.contains(this) && this.hasAttribute("data-atlas-activity-anchor"))
          return new DOMRect(0, 150 - scroll.scrollTop, 400, 30);
        return originalRect.call(this);
      },
    );
    const originalScroll = Object.getOwnPropertyDescriptor(
      HTMLElement.prototype,
      "scrollIntoView",
    );
    HTMLElement.prototype.scrollIntoView = function () {
      const scroll = this.closest<HTMLElement>(selector);
      if (scroll) {
        scroll.scrollTop = 100;
        root.scrollTop = 719;
      }
    };
    try {
      render(
        <StrictMode>
          <QueryClientProvider client={client}>
            <SearchProfileProvider>
              <ConfigProvider theme={{ token: { motion: false } }}>
                <Flow />
              </ConfigProvider>
            </SearchProfileProvider>
          </QueryClientProvider>
        </StrictMode>,
      );
      const opener = screen.getByRole("button", { name: "Open landed parent" });
      fireEvent.click(opener);
      await waitFor(() => expect(document.querySelector(selector)).not.toBeNull());
      const scroll = document.querySelector<HTMLElement>(selector)!;
      const nested = await screen.findByRole("link", { name: "Nested Rule" });
      await waitFor(() =>
        expect(scroll.scrollTop).toBe(reading === "landed" ? 100 : 0),
      );
      expect(document.documentElement.scrollTop).toBe(0);
      scroll.scrollTop = 425;
      // Preview positioning reacts to captured scroll events. Its rerender must
      // not turn the same embedded landing into another first-arrival scroll.
      fireEvent.scroll(scroll);
      expect(scroll.scrollTop).toBe(425);
      nested.focus();
      fireEvent.click(nested);
      await waitFor(() =>
        expect(
          screen.getByRole(host === "narrow" ? "dialog" : "heading", {
            name: "Linked rule",
          }),
        ).toBeVisible(),
      );
      let finish: (() => void) | undefined;
      if (kind === "ability" && reading === "landed") {
        client.removeQueries({ queryKey: ["embedded-reading"] });
        // Back may remount the held read under StrictMode. Keep every attempt
        // pending until the test releases the ability content.
        let release!: () => void;
        const pending = new Promise<EmbeddedReadingBatchView>((resolve) => {
          release = () => resolve(batch);
        });
        getAbilities.mockImplementation(() => {
          finish = release;
          return pending;
        });
      }
      fireEvent.click(screen.getByRole("button", { name: "Back" }));
      if (kind === "ability" && reading === "landed") {
        await waitFor(() => expect(finish).toBeDefined());
        scroll.scrollTop = 0;
        expect(screen.queryByRole("link", { name: "Nested Rule" })).toBeNull();
        await act(async () => finish!());
      }
      const returned = await screen.findByRole("link", { name: "Nested Rule" });
      await waitFor(() => expect(scroll.scrollTop).toBe(425));
      expect(returned).toHaveFocus();
      expect(document.documentElement.scrollTop).toBe(0);
      const closeName = "Close reference preview";
      fireEvent.click(screen.getByRole("button", { name: closeName }));
      await waitFor(() =>
        expect(screen.queryByRole("button", { name: closeName })).toBeNull(),
      );
      expect(opener).toHaveFocus();
      // Allow the new host's jsdom geometry to be installed before its cached
      // target could synchronously mount. The address is still a fresh opening.
      client.removeQueries({ queryKey: ["record-detail"] });
      fireEvent.click(opener);
      await screen.findByRole("link", { name: "Nested Rule" });
      await waitFor(() =>
        expect(document.querySelector<HTMLElement>(selector)!.scrollTop).toBe(
          reading === "landed" ? 100 : 0,
        ),
      );
    } finally {
      cleanup();
      client.clear();
      vi.restoreAllMocks();
      if (originalScroll)
        Object.defineProperty(HTMLElement.prototype, "scrollIntoView", originalScroll);
      else Reflect.deleteProperty(HTMLElement.prototype, "scrollIntoView");
      root.scrollTop = priorOuterScroll;
    }
  },
);

it("restores a header trait trigger and body scroll through mixed history without leaving its Drawer", async () => {
  const actor = detailFixture(
    "actors:abrikandilu",
    "Abrikandilu",
    "abilities:darkvision",
  );
  const darkvision = detailFixture(
    "abilities:darkvision",
    "Darkvision",
    "spells:darkness",
  );
  const darkness = detailFixture("spells:darkness", "Darkness", "rules:unused");
  for (const [detail, label] of [
    [actor, "Darkvision"],
    [darkvision, "Darkness"],
  ] as const) {
    const body = detail.presentation.content[0].body;
    if (body.kind === "html")
      body.html = `<p><a data-atlas-reference="0" href="#">${label}</a></p>`;
  }
  darkness.presentation.content[0].body = { kind: "plain", text: "Darkness body." };
  const help = {
    definition_key: "trait:concentrate",

    destination: { kind: "definition" as const, key: "trait:concentrate" },
  };
  darkness.presentation.identity.traits = [
    {
      kind: "trait",
      trait_key: "trait:concentrate",
      value: "concentrate",
      label: "Concentrate",
      help,
    },
  ];
  const trait: DefinitionDetailView = {
    artifact_generation: darkness.artifact_generation,
    definition_key: "trait:concentrate",
    label: "Concentrate",
    help,
    content: {
      body: { kind: "plain", text: "Concentrate trait body." },
      references: [],
    },

    notices: [],

    related_filters: [],
    publications: [],
  };
  const records = new Map(
    [actor, darkvision, darkness].map((detail) => [detail.record.record_key, detail]),
  );
  vi.mocked(getRecordDetail).mockImplementation(async ({ record_key: key }) =>
    records.get(key)!,
  );
  vi.mocked(getDefinitionDetail).mockResolvedValue(trait);
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  function Flow() {
    const preview = useRecordPreview();
    return (
      <>
        <a href="/traits/trait:concentrate">Unrelated host link</a>
        <button
          onClick={(event) =>
            preview.open(actor.record.record_key, event.currentTarget, actor.selected)
          }
        >
          Open Abrikandilu
        </button>
        <RecordPreviewDrawer preview={preview} />
      </>
    );
  }
  render(
    <RouterTestContext>
      <QueryClientProvider client={client}>
        <ConfigProvider theme={{ token: { motion: false } }}>
          <Flow />
        </ConfigProvider>
      </QueryClientProvider>
    </RouterTestContext>,
  );
  const opener = screen.getByRole("button", { name: "Open Abrikandilu" });
  opener.focus();
  fireEvent.click(opener);
  let drawer = await screen.findByRole("dialog", { name: "Abrikandilu" });
  const pane = drawer.querySelector<HTMLElement>(".record-preview-drawer__body")!;
  pane.scrollTop = 112;
  const darkvisionLink = within(drawer).getByRole("link", { name: "Darkvision" });
  darkvisionLink.focus();
  fireEvent.click(darkvisionLink);
  drawer = await screen.findByRole("dialog", { name: "Darkvision" });
  pane.scrollTop = 265;
  const darknessLink = within(drawer).getByRole("link", { name: "Darkness" });
  darknessLink.focus();
  fireEvent.click(darknessLink);
  drawer = await screen.findByRole("dialog", { name: "Darkness" });
  pane.scrollTop = 650;
  const header = within(drawer)
    .getByRole("heading", { name: "Darkness" })
    .closest("header")!;
  const concentrate = within(header).getByRole("link", { name: "Concentrate" });
  concentrate.focus();
  fireEvent.click(concentrate);
  drawer = await screen.findByRole("dialog", { name: "Concentrate" });
  expect(within(drawer).getByText("Concentrate trait body.")).toBeVisible();
  fireEvent.click(within(drawer).getByRole("button", { name: "Back" }));
  drawer = await screen.findByRole("dialog", { name: "Darkness" });
  const returnedHeader = within(drawer)
    .getByRole("heading", { name: "Darkness" })
    .closest("header")!;
  await waitFor(() =>
    expect(
      within(returnedHeader).getByRole("link", { name: "Concentrate" }),
    ).toHaveFocus(),
  );
  expect(pane.scrollTop).toBe(650);
  expect(screen.getByRole("link", { name: "Unrelated host link" })).not.toHaveFocus();
  fireEvent.click(within(drawer).getByRole("button", { name: "Back" }));
  drawer = await screen.findByRole("dialog", { name: "Darkvision" });
  await waitFor(() =>
    expect(within(drawer).getByRole("link", { name: "Darkness" })).toHaveFocus(),
  );
  expect(pane.scrollTop).toBe(265);
  fireEvent.click(within(drawer).getByRole("button", { name: "Back" }));
  drawer = await screen.findByRole("dialog", { name: "Abrikandilu" });
  await waitFor(() =>
    expect(within(drawer).getByRole("link", { name: "Darkvision" })).toHaveFocus(),
  );
  expect(pane.scrollTop).toBe(112);
  fireEvent.click(
    within(drawer).getByRole("button", { name: "Close reference preview" }),
  );
  await waitFor(() => expect(opener).toHaveFocus());
});

const graphHref =
  "/search/records/rules:graph?record_view=explore&record_tab=progression&record_progression_view=graph";

function graphReferenceFlow(href = graphHref) {
  const history = createMemoryHistory({ initialEntries: [href] });
  const router = createAtlasRouter(history);
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  const rememberHandoff = vi.fn();
  function Flow() {
    const preview = useRecordPreview();
    const visit = useRecordReadingVisit();
    return (
      <>
        <output data-testid="graph-visit">{visit}</output>
        {["first", "second", "third"].map((id) => (
          <button
            key={id}
            data-testid={id}
            onClick={(event) =>
              preview.open("rules:" + id, event.currentTarget, undefined, undefined, {
                kind: "progression-graph",
                linkKey: id,
                rememberHandoff,
              })
            }
          >
            Open {id} from graph
          </button>
        ))}
        <RecordPreviewDrawer preview={preview} />
      </>
    );
  }
  render(
    <RouterTestContext router={router}>
      <QueryClientProvider client={client}>
        <ConfigProvider theme={{ token: { motion: false } }}>
          <Flow />
        </ConfigProvider>
      </QueryClientProvider>
    </RouterTestContext>,
  );
  return {
    history,
    rememberHandoff,
    visit: () => screen.getByTestId("graph-visit").textContent,
    open: (id: string) => fireEvent.click(screen.getByTestId(id)),
  };
}

test("a pending graph reference has one history entry before and after its loading drawer appears", async () => {
  const pending = new Map<string, (detail: ReturnType<typeof detailFixture>) => void>();
  vi.mocked(getRecordDetail).mockImplementation(
    ({ record_key: key }) => new Promise((resolve) => pending.set(key, resolve)),
  );
  const flow = graphReferenceFlow();
  const graphVisit = flow.visit();
  const baseIndex = flow.history.location.state.__TSR_index;

  act(() => {
    flow.open("first");
    flow.open("second");
  });
  expect(flow.history.location.state.__TSR_index).toBe(baseIndex + 1);
  expect(flow.history.location.state.__TSR_key).not.toBe(graphVisit);
  expect(flow.history.location.href).toBe(graphHref);
  expect(flow.visit()).toBe(graphVisit);

  await screen.findByText("Loading record…");
  flow.open("third");
  expect(flow.history.location.state.__TSR_index).toBe(baseIndex + 1);
  expect(flow.visit()).toBe(graphVisit);
  await waitFor(() => expect(pending.has("rules:third")).toBe(true));

  expect(pending.has("rules:second")).toBe(true);
  await act(async () => {
    pending.get("rules:first")?.(detailFixture("rules:first", "First record"));
    pending.get("rules:second")?.(detailFixture("rules:second", "Second record"));
  });
  expect(screen.queryByRole("heading", { name: "First record" })).toBeNull();
  expect(screen.queryByRole("heading", { name: "Second record" })).toBeNull();

  const opener = screen.getByTestId("third");
  const dialogAtFocus = vi.fn(() => screen.queryByRole("dialog"));
  opener.addEventListener("focus", dialogAtFocus);
  await act(async () => flow.history.back());
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(opener).toHaveFocus();
  expect(dialogAtFocus).toHaveReturnedWith(null);
  expect(flow.visit()).toBe(graphVisit);

  // Forward must supply a live request after Back cancelled the pending one.
  pending.delete("rules:third");
  await act(async () => flow.history.forward());
  await waitFor(() => expect(pending.has("rules:third")).toBe(true));
  await act(async () =>
    pending.get("rules:third")?.(detailFixture("rules:third", "Third record")),
  );
  expect(await screen.findByRole("dialog", { name: "Third record" })).toBeVisible();
  expect(flow.visit()).toBe(graphVisit);
  fireEvent.click(screen.getByRole("button", { name: "Close reference preview" }));
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(flow.history.location.state.__TSR_index).toBe(baseIndex);
  expect(flow.visit()).toBe(graphVisit);
  await act(async () => flow.history.forward());
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(flow.visit()).not.toBe(graphVisit);
});

test("a nested graph preview opens its full page from the exact graph entry", async () => {
  vi.mocked(getRecordDetail).mockImplementation(async ({ record_key: key }) =>
    key === "rules:first"
      ? detailFixture(key, "First record", "rules:second")
      : detailFixture(key, "Linked rule"),
  );
  const flow = graphReferenceFlow();
  const base = flow.history.location;
  const graphVisit = flow.visit();
  flow.open("first");
  const first = await screen.findByRole("dialog", { name: "First record" });
  fireEvent.click(within(first).getByRole("link", { name: "Nested Rule" }));
  const second = await screen.findByRole("dialog", { name: "Linked rule" });
  expect(flow.history.location.state.__TSR_index).toBe(base.state.__TSR_index + 2);
  expect(flow.visit()).toBe(graphVisit);

  const fullPage = within(second).getByRole("link", {
    name: "Open reference full page",
  });
  const fullHref = "/records/rules:second";
  expect(fullPage).toHaveAttribute("href", fullHref);
  fireEvent.click(fullPage);
  await waitFor(() => expect(flow.history.location.href).toBe(fullHref));
  expect(flow.rememberHandoff).toHaveBeenCalledTimes(1);
  expect(flow.history.location.state.__TSR_index).toBe(base.state.__TSR_index + 1);
  expect(screen.queryByRole("dialog")).toBeNull();

  await act(async () => flow.history.back());
  expect(flow.history.location).toEqual(base);
  expect(flow.visit()).toBe(graphVisit);
  expect(screen.queryByRole("dialog")).toBeNull();
  await act(async () => flow.history.forward());
  expect(flow.history.location.href).toBe(fullHref);
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("a stale contextual entry keeps the graph drawer open if handoff cannot verify it", async () => {
  vi.mocked(getRecordDetail).mockImplementation(async ({ record_key: key }) =>
    detailFixture(key, "First record"),
  );
  const flow = graphReferenceFlow();
  flow.open("first");
  const drawer = await screen.findByRole("dialog", { name: "First record" });
  const { href, state } = flow.history.location;
  await act(async () => flow.history.replace(href, state));
  fireEvent.click(
    within(drawer).getByRole("link", { name: "Open reference full page" }),
  );
  expect(screen.getByRole("alert")).toHaveTextContent("Try the link again");
  expect(drawer).toBeVisible();
  expect(flow.rememberHandoff).not.toHaveBeenCalled();
  expect(flow.history.location.href).toBe(href);
});

test("a competing navigation cancels a graph full-page handoff", async () => {
  vi.mocked(getRecordDetail).mockImplementation(async ({ record_key: key }) =>
    detailFixture(key, "First record"),
  );
  const flow = graphReferenceFlow();
  const graphVisit = flow.visit();
  flow.open("first");
  const drawer = await screen.findByRole("dialog", { name: "First record" });
  const back = vi.spyOn(flow.history, "back").mockImplementation(() => undefined);
  fireEvent.click(
    within(drawer).getByRole("link", { name: "Open reference full page" }),
  );
  expect(back).toHaveBeenCalledOnce();
  expect(flow.rememberHandoff).toHaveBeenCalledOnce();
  expect(flow.visit()).toBe(graphVisit);
  back.mockRestore();

  await act(async () => flow.history.push("/lists"));
  expect(flow.history.location.href).toBe("/lists");
  expect(screen.queryByRole("dialog")).toBeNull();
  await act(async () => flow.history.back());
  await waitFor(() => expect(flow.visit()).toBe(graphVisit));
  expect(flow.history.location.href).toBe(graphHref);
});

test("a drawer family link returns to its standalone graph before opening the family", async () => {
  const detail = detailFixture("rules:first", "First record");
  detail.equipment_family = { id: "test-family", name: "Related family" };
  vi.mocked(getRecordDetail).mockResolvedValue(detail);
  const flow = graphReferenceFlow(
    "/records/rules:graph?record_view=explore&record_tab=progression&record_progression_view=graph",
  );
  const base = flow.history.location;
  flow.open("first");
  const drawer = await screen.findByRole("dialog", { name: "First record" });
  const family = within(drawer).getByRole("link", { name: "Related family" });
  const href = "/families/equipment/test-family";
  expect(family).toHaveAttribute("href", href);
  fireEvent.click(family);
  await waitFor(() => expect(flow.history.location.href).toBe(href));
  expect(screen.queryByRole("dialog")).toBeNull();
  await act(async () => flow.history.back());
  expect(flow.history.location).toEqual(base);
  expect(screen.queryByRole("dialog")).toBeNull();
});
