import { AtlasCompatibilityError } from "../api/compatibility";
import { createAtlasQueryClient } from "./queryClient";
import { AtlasApiError, rollFlatCheck } from "../api/atlasApi";
import { clearCompatibilityFailure } from "../api/compatibility";
import { QueryObserver } from "@tanstack/react-query";
import { waitFor } from "@testing-library/react";
import { AtlasConnectionError, availabilityFor } from "../api/availability";

it("recovers a transient read before reporting a connection failure", async () => {
  const client = createAtlasQueryClient();
  const read = vi
    .fn()
    .mockRejectedValueOnce(new AtlasConnectionError(false, "offline"))
    .mockResolvedValueOnce("ready");
  await expect(
    client.fetchQuery({
      queryKey: ["record"],
      retryDelay: 0,
      queryFn: () => {
        expect(availabilityFor(client).visible()).toBeNull();
        return read();
      },
    }),
  ).resolves.toBe("ready");
  expect(read).toHaveBeenCalledTimes(2);
  expect(availabilityFor(client).visible()).toBeNull();
  client.clear();
});

it("reports exhausted reads once and clears connection status when readiness recovers", async () => {
  const client = createAtlasQueryClient();
  const error = new AtlasConnectionError(false, "offline");
  const read = vi.fn().mockRejectedValue(error);
  await expect(
    client.fetchQuery({ queryKey: ["record"], retryDelay: 0, queryFn: read }),
  ).rejects.toBe(error);
  expect(read).toHaveBeenCalledTimes(2);
  expect(availabilityFor(client).visible()).toBe(error);
  await client.fetchQuery({
    queryKey: ["readiness"],
    queryFn: async () => ({ status: "ready" }),
  });
  expect(availabilityFor(client).visible()).toBeNull();
  client.clear();
});

it("never replays an unconfirmed mutation when readiness recovers", async () => {
  const client = createAtlasQueryClient();
  const error = new AtlasConnectionError(true, "connection lost");
  const write = vi.fn().mockRejectedValue(error);
  const mutation = client.getMutationCache().build(client, { mutationFn: write });
  await expect(mutation.execute(undefined)).rejects.toBe(error);
  expect(availabilityFor(client).visible()).toBe(error);
  await client.fetchQuery({
    queryKey: ["readiness"],
    queryFn: async () => ({ status: "ready" }),
  });
  await client.invalidateQueries();
  expect(write).toHaveBeenCalledTimes(1);
  client.clear();
});

it("keeps reference unavailability shared until the collection is ready", async () => {
  const client = createAtlasQueryClient();
  const error = new AtlasApiError(422, "projection policy internals", {
    code: "artifact_incompatible",
    message: "projection policy internals",
  });
  await expect(
    client.fetchQuery({
      queryKey: ["record"],
      queryFn: async () => {
        throw error;
      },
    }),
  ).rejects.toBe(error);
  expect(availabilityFor(client).visible()).toBe(error);
  await client.fetchQuery({
    queryKey: ["readiness"],
    queryFn: async () => ({ status: "blocked" }),
  });
  expect(availabilityFor(client).visible()).toBe(error);
  await client.fetchQuery({
    queryKey: ["readiness"],
    staleTime: 0,
    queryFn: async () => ({ status: "ready" }),
  });
  expect(availabilityFor(client).visible()).toBeNull();
  client.clear();
});

it("clears a workspace failure when only reference data remains blocked", async () => {
  const client = createAtlasQueryClient();
  const access = new AtlasApiError(500, "denied", {
    code: "workspace_access_failed",
    message: "denied",
  });
  await expect(
    client.fetchQuery({
      queryKey: ["saved-list"],
      queryFn: async () => {
        throw access;
      },
      retry: false,
    }),
  ).rejects.toBe(access);
  expect(availabilityFor(client).visible()).toBe(access);
  await client.fetchQuery({
    queryKey: ["readiness"],
    queryFn: async () => ({
      status: "blocked",
      reference_error: { code: "index_unavailable", message: "unbuilt" },
    }),
  });
  expect(availabilityFor(client).visible()).toBeNull();
  client.clear();
});

it("recovers visible failed reads when another read proves reconnection", async () => {
  const client = createAtlasQueryClient();
  const error = new AtlasConnectionError(false, "offline");
  const read = vi.fn().mockRejectedValueOnce(error).mockResolvedValue("updated record");
  const observer = new QueryObserver(client, {
    queryKey: ["record"],
    queryFn: read,
    retry: false,
  });
  const unsubscribe = observer.subscribe(() => {});
  await waitFor(() => expect(observer.getCurrentResult().error).toBe(error));
  await client.fetchQuery({
    queryKey: ["another-record"],
    queryFn: async () => "ready",
  });
  await waitFor(() => expect(observer.getCurrentResult().data).toBe("updated record"));
  expect(availabilityFor(client).visible()).toBeNull();
  expect(read).toHaveBeenCalledTimes(2);
  unsubscribe();
  client.clear();
});

it.each([
  new AtlasApiError(400, "Invalid query"),
  new AtlasCompatibilityError("other-contract"),
])("does not retry a permanent read failure: %s", async (error) => {
  const client = createAtlasQueryClient();
  const read = vi.fn().mockRejectedValue(error);
  await expect(
    client.fetchQuery({ queryKey: ["permanent"], retryDelay: 0, queryFn: read }),
  ).rejects.toBe(error);
  expect(read).toHaveBeenCalledOnce();
  expect(availabilityFor(client).visible()).toBeNull();
  client.clear();
});

it("never replays a transient random command during read recovery", async () => {
  clearCompatibilityFailure();
  const fetch = vi.fn().mockRejectedValue(new TypeError("roll response lost"));
  vi.stubGlobal("fetch", fetch);
  const client = createAtlasQueryClient();
  try {
    const roll = client.getMutationCache().build(client, {
      mutationFn: () => rollFlatCheck({ dc: 15 }),
    });
    await expect(roll.execute(undefined)).rejects.toMatchObject({ write: true });
    await client.fetchQuery({
      queryKey: ["readiness"],
      queryFn: async () => ({ status: "ready" }),
    });
    await client.invalidateQueries();
    expect(fetch).toHaveBeenCalledOnce();
    expect(fetch.mock.calls[0][0]).toBe("/api/rolls/flat-check");
    expect(fetch.mock.calls[0][1]).not.toHaveProperty("intent");
  } finally {
    client.clear();
    vi.unstubAllGlobals();
  }
});

it.each([true, false])(
  "recovers only eligible failures in either order (offline first %s)",
  async (offlineFirst) => {
    const client = createAtlasQueryClient();
    const failed = (code: "index_unavailable" | "workspace_access_failed") =>
      new AtlasApiError(422, code, { code, message: code });
    const observe = async (key: string, cause: Error) => {
      const read = vi.fn().mockRejectedValueOnce(cause).mockResolvedValue("current");
      const observer = new QueryObserver(client, {
        queryKey: [key],
        queryFn: read,
        retry: false,
      });
      const unsubscribe = observer.subscribe(() => {});
      await waitFor(() => expect(observer.getCurrentResult().error).toBe(cause));
      return { read, observer, unsubscribe };
    };
    const offline = () =>
      observe("offline", new AtlasConnectionError(false, "offline"));
    const first = offlineFirst && (await offline());
    const reference = await observe("reference", failed("index_unavailable"));
    const saved = await observe("saved", failed("workspace_access_failed"));
    const transport = first || (await offline());
    await client.fetchQuery({ queryKey: ["unrelated"], queryFn: async () => true });
    await waitFor(() =>
      expect(transport.observer.getCurrentResult().data).toBe("current"),
    );
    expect(reference.read).toHaveBeenCalledOnce();
    expect(saved.read).toHaveBeenCalledOnce();
    await client.fetchQuery({
      queryKey: ["readiness"],
      queryFn: async () => ({
        status: "blocked",
        reference_error: { code: "index_unavailable" },
      }),
    });
    await waitFor(() => expect(saved.observer.getCurrentResult().data).toBe("current"));
    expect(reference.read).toHaveBeenCalledOnce();
    await client.fetchQuery({
      queryKey: ["readiness"],
      staleTime: 0,
      queryFn: async () => ({ status: "ready" }),
    });
    await waitFor(() =>
      expect(reference.observer.getCurrentResult().data).toBe("current"),
    );
    for (const entry of [reference, saved, transport]) {
      expect(entry.read).toHaveBeenCalledTimes(2);
      entry.unsubscribe();
    }
    client.clear();
  },
);

it("isolates clients, skips in-flight reads, stales inactive failures and bounds retries", async () => {
  const client = createAtlasQueryClient();
  const other = createAtlasQueryClient();
  const error = new AtlasConnectionError(false, "offline");
  const once = vi.fn().mockRejectedValueOnce(error).mockResolvedValue("current");
  const offline = vi.fn().mockRejectedValue(error);
  const inactive = new QueryObserver(client, {
    queryKey: ["inactive"],
    queryFn: once,
    retry: false,
  });
  const unmount = inactive.subscribe(() => {});
  const active = new QueryObserver(client, {
    queryKey: ["active"],
    queryFn: offline,
    retry: false,
  });
  const stop = active.subscribe(() => {});
  await waitFor(() => expect(inactive.getCurrentResult().error).toBe(error));
  unmount();
  expect(availabilityFor(other).visible()).toBeNull();
  await other.fetchQuery({
    queryKey: ["readiness"],
    queryFn: async () => ({ status: "ready" }),
  });
  expect(availabilityFor(client).visible()).toBe(error);
  const reconnect = () =>
    client.fetchQuery({
      queryKey: ["unrelated"],
      queryFn: async () => true,
      staleTime: 0,
    });
  await reconnect();
  await waitFor(() => expect(offline).toHaveBeenCalledTimes(2));
  expect(availabilityFor(client).visible()).toBe(error);
  expect(client.getQueryState(["inactive"])?.isInvalidated).toBe(true);
  expect(once).toHaveBeenCalledOnce();
  const resume = inactive.subscribe(() => {});
  await waitFor(() => expect(inactive.getCurrentResult().data).toBe("current"));
  expect(offline).toHaveBeenCalledTimes(3);
  stop();
  resume();
  client.clear();
  other.clear();
});

it("uses a reconnected readiness read to release hidden reference failures without replaying failed siblings", async () => {
  const client = createAtlasQueryClient();
  const offline = new AtlasConnectionError(false, "offline");
  const missing = new AtlasApiError(422, "blocked", {
    code: "index_unavailable",
    message: "blocked",
  });
  const sibling = vi.fn().mockRejectedValue(offline);
  const readiness = vi
    .fn()
    .mockRejectedValueOnce(offline)
    .mockResolvedValue({ status: "ready" });
  const reference = vi.fn().mockRejectedValueOnce(missing).mockResolvedValue("current");
  const observe = (key: string, read: () => Promise<unknown>) => {
    const observer = new QueryObserver(client, {
      queryKey: [key],
      queryFn: read,
      retry: false,
    });
    return observer.subscribe(() => {});
  };
  const stops = [
    observe("reference", reference),
    observe("still-offline", sibling),
    observe("readiness", readiness),
  ];
  try {
    await waitFor(() => {
      expect(client.getQueryState(["reference"])?.error).toBe(missing);
      expect(client.getQueryState(["still-offline"])?.error).toBe(offline);
      expect(client.getQueryState(["readiness"])?.error).toBe(offline);
    });
    await client.fetchQuery({ queryKey: ["another-read"], queryFn: async () => true });
    await waitFor(() => expect(client.getQueryData(["reference"])).toBe("current"));
    for (const read of [sibling, readiness, reference])
      expect(read).toHaveBeenCalledTimes(2);
    expect(availabilityFor(client).visible()).toBe(offline);
  } finally {
    stops.forEach((stop) => stop());
    client.clear();
  }
});
