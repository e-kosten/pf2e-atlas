import type { QueryClient } from "@tanstack/react-query";
import type { AppError } from "../generated/atlas";
/** A transport failure says nothing about whether an in-flight write committed. */
export class AtlasConnectionError extends Error {
  constructor(
    readonly write: boolean,
    readonly cause: unknown,
  ) {
    super("Unable to connect to Atlas");
    this.name = "AtlasConnectionError";
  }
}

const availabilityCodes = new Set([
  "artifact_incompatible",
  "artifact_not_ready",
  "setup_required",
  "index_unavailable",
  "workspace_access_failed",
  "workspace_maintenance_required",
]);
export function isAvailabilityFailure(error: unknown): error is { appError: AppError } {
  if (!error || typeof error !== "object" || !("appError" in error)) return false;
  const value = error.appError;
  return (
    !!value &&
    typeof value === "object" &&
    "code" in value &&
    typeof value.code === "string" &&
    availabilityCodes.has(value.code)
  );
}
export function isWorkspaceFailure(error: unknown): boolean {
  return (
    isAvailabilityFailure(error) &&
    (error.appError.code === "workspace_access_failed" ||
      error.appError.code === "workspace_maintenance_required" ||
      error.appError.code === "setup_required")
  );
}
export type AtlasAvailabilityFailure = AtlasConnectionError | { appError: AppError };

export type RetryEligibility = (error: unknown) => boolean;

type Cause = "connection" | "workspace" | "reference";
function cause(error: unknown): Cause | undefined {
  if (error instanceof AtlasConnectionError) return "connection";
  if (isAvailabilityFailure(error))
    return isWorkspaceFailure(error) ? "workspace" : "reference";
}

function availabilityStore() {
  const failures = new Map<Cause, AtlasAvailabilityFailure>();
  const listeners = new Set<() => void>();
  const visible = () =>
    failures.get("connection") ??
    failures.get("workspace") ??
    failures.get("reference") ??
    null;
  function notify(previous: AtlasAvailabilityFailure | null) {
    if (previous !== visible()) for (const listener of listeners) listener();
  }
  return {
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    visible,
    report(error: unknown) {
      if (!(error instanceof AtlasConnectionError) && !isAvailabilityFailure(error))
        return;
      const previous = visible();
      if (
        error instanceof AtlasConnectionError &&
        !error.write &&
        previous instanceof AtlasConnectionError &&
        previous.write
      )
        return;
      failures.set(cause(error)!, error);
      notify(previous);
    },
    // The shell displays a single failure. A read can release several independent
    // causes, including one hidden by a higher priority notice.
    recover(
      readiness?: unknown,
      alreadyRetried?: RetryEligibility,
    ): RetryEligibility | undefined {
      if (!failures.size) return;
      const previous = visible();
      const released = new Set<Cause>();
      const release = (key: Cause) => {
        if (!alreadyRetried?.(failures.get(key)) && failures.delete(key))
          released.add(key);
      };
      release("connection");
      if (readiness && typeof readiness === "object") {
        if ("status" in readiness && readiness.status === "ready") {
          release("workspace");
          release("reference");
        } else if ("reference_error" in readiness && readiness.reference_error) {
          release("workspace");
        }
      }
      notify(previous);
      if (released.size)
        return (error: unknown) => {
          const key = cause(error);
          return key !== undefined && released.has(key);
        };
    },
  };
}

const stores = new WeakMap<QueryClient, ReturnType<typeof availabilityStore>>();

export function availabilityFor(client: QueryClient) {
  let store = stores.get(client);
  if (!store) {
    store = availabilityStore();
    stores.set(client, store);
  }
  return store;
}
