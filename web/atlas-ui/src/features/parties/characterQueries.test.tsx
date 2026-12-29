import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { act, renderHook, waitFor } from "@testing-library/react";
import type { PropsWithChildren } from "react";
import { deferred } from "../../test/deferred";
import { retireReferenceQueries } from "../../shared/queries/referenceQueries";
import { useCharacter, refreshCharacters } from "./characterQueries";

const api = vi.hoisted(() => ({ getCharacter: vi.fn() }));
vi.mock("../../api/atlasApi", async (original) => ({
  ...(await original<typeof import("../../api/atlasApi")>()),
  ...api,
}));

const reader = (client: QueryClient, key: string) =>
  renderHook(() => useCharacter(key), {
    wrapper: ({ children }: PropsWithChildren) => (
      <QueryClientProvider client={client}>{children}</QueryClientProvider>
    ),
  });
const createClient = () =>
  new QueryClient({ defaultOptions: { queries: { retry: false, staleTime: 20_000 } } });
const character = (key: string, revision: number) => ({
  character_key: key,
  name: key,
  character_revision: revision,
  imported: false,
  parties: [],
  sections: [],
});
beforeEach(() => {
  api.getCharacter.mockReset();
});

it("keeps a saved character subscribed through rule preview retirement and later saves", async () => {
  const client = createClient();
  let revision = 1;
  api.getCharacter.mockImplementation(async (key) => character(key, revision));
  const first = reader(client, "one");
  const other = reader(client, "other");
  await waitFor(() => expect(first.result.current.data).toEqual(character("one", 1)));
  await act(async () => {
    await retireReferenceQueries(client);
  });
  expect(first.result.current.data).toEqual(character("one", 1));
  revision = 2;
  await act(async () => {
    await refreshCharacters(client, "one");
  });
  await waitFor(() => expect(first.result.current.data).toEqual(character("one", 2)));
  expect(client.getQueryData(["character", "one"])).toEqual(character("one", 2));
  expect(other.result.current.data).toEqual(character("other", 1));
  first.unmount();
  const back = reader(client, "one");
  expect(back.result.current.data).toEqual(character("one", 2));
});

it("cancels first reads before refreshing a saved character", async () => {
  const client = createClient();
  const held = deferred<ReturnType<typeof character>>();
  api.getCharacter
    .mockReturnValueOnce(held.promise)
    .mockResolvedValue(character("one", 2));
  const first = reader(client, "one");
  const signal = api.getCharacter.mock.calls[0][1];
  let refresh!: Promise<void>;
  act(() => {
    refresh = refreshCharacters(client, "one");
  });
  expect(signal.aborted).toBe(true);
  await act(async () => {
    held.resolve(character("one", 1));
    await refresh;
  });
  await waitFor(() => expect(first.result.current.data).toEqual(character("one", 2)));
  expect(client.getQueryData(["character", "one"])).toEqual(character("one", 2));
});
