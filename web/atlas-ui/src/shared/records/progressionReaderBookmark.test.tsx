import { recordProgressionRoot } from "./recordExploreQueries";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { createMemoryHistory } from "@tanstack/react-router";
import { fireEvent, render } from "@testing-library/react";
import { createAtlasRouter } from "../../app/router";
import type { ProgressionRequest, ProgressionView } from "../../generated/atlas";
import { detailFixture } from "../../test/fixtures";
import { RouterTestContext } from "../../test/router";
import { RecordProgression } from "./RecordProgression";
import { progressionVisitKey, scopeProgressionVisit } from "./progressionVisit";

vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  getProgressionSubject: (await import("../../test/progression")).emptyPathContext,
  getProgression: (request: ProgressionRequest): Promise<ProgressionView> =>
    Promise.resolve({
      record: { title: "Record", navigation: detail.selected },
      artifact_generation: request.artifact_generation,
      result: {
        kind: "overview",
        prerequisites: [],
        required_by: { entries: [] },
        ancestry_feat_pools: [],
        access_pools: [],
        available_through: {
          access_providers: { entries: [], next_offset: null },
          ancestry_routes: { entries: [] },
        },
      },
    }),
}));

const detail = {
  ...detailFixture("feats:SpeakerDefense01"),
  progression: { inline_links: [], has_prerequisite_dependents: false },
};

it.each(["leave", "scroll"] as const)(
  "handles a user choosing to %s before the reader can restore its offset",
  (action) => {
    const route = `/records/${detail.selected.record_key}?record_view=explore&record_tab=progression`;
    const router = createAtlasRouter(createMemoryHistory({ initialEntries: [route] }));
    const client = new QueryClient();
    const location = router.latestLocation;
    const visit = scopeProgressionVisit(
      router,
      location.state.__TSR_key ?? location.href,
    );
    const queryKey = progressionVisitKey(
      visit,
      detail.artifact_generation,
      detail.selected,
      "view",
    );
    const savedOffset = 600;
    client.setQueryData(queryKey, { mode: "list", scroll: { list: savedOffset } });

    let notifyResize!: () => void;
    vi.stubGlobal(
      "ResizeObserver",
      class Observer {
        constructor(private callback: ResizeObserverCallback) {}
        observe(target: Element) {
          if (target.matches(".record-progression__view"))
            notifyResize = () => this.callback([], this);
        }
        disconnect() {}
        unobserve() {}
      },
    );
    const container = document.createElement("div");
    container.style.overflowY = "auto";
    document.body.append(container);
    let height = 300;
    Object.defineProperties(container, {
      scrollHeight: { get: () => height },
      clientHeight: { value: 200 },
    });
    const mount = () =>
      render(
        <QueryClientProvider client={client}>
          <RouterTestContext router={router}>
            <RecordProgression
              detail={recordProgressionRoot(detail)}
              workspace={{
                visit: location.state.__TSR_key ?? location.href,
                fillPane: false,
                transition: {
                  mode: "list",
                  request: vi.fn(),
                  cancel: vi.fn(),
                  retry: vi.fn(),
                },
                renderLayout: (_, body) => body,
              }}
              onReference={() => {}}
            />
          </RouterTestContext>
        </QueryClientProvider>,
        { container },
      );
    const reader = mount();
    try {
      expect(container.scrollTop).toBe(0);
      if (action === "scroll") {
        fireEvent.wheel(container, { deltaY: 35 });
        container.scrollTop = 35;
        height = 1100;
        notifyResize();
        expect(container.scrollTop).toBe(35);
        reader.unmount();
        expect(client.getQueryData(queryKey)).toMatchObject({ scroll: { list: 35 } });
      } else {
        reader.unmount();
        height = 1100;
        notifyResize();
        expect(container.scrollTop).toBe(0);
        expect(client.getQueryData(queryKey)).toMatchObject({
          scroll: { list: savedOffset },
        });
      }
    } finally {
      reader.unmount();
      container.remove();
      client.clear();
      vi.unstubAllGlobals();
    }
  },
);
