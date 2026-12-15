import { useMutation } from "@tanstack/react-query";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { isUnconfirmedMutation } from "../../api/apiError";
import { savedEditConflictFields } from "../../shared/feedback/savedEditConflict";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import {
  useDesktopHistoryGuard,
  useTabCloseGuard,
  type TabCloseGuard,
} from "../../app/DesktopTabContext";

export function isArchiveConflict(error: unknown) {
  return savedEditConflictFields(error)?.includes("archived") === true;
}

export function useArchiveError(
  error: Error | null,
  target: boolean | undefined,
  saved: boolean | undefined,
  reset: () => void,
) {
  const confirmed =
    error != null &&
    target !== undefined &&
    saved === target &&
    (isUnconfirmedMutation(error) || isArchiveConflict(error));
  useEffect(() => {
    if (confirmed) reset();
  }, [confirmed, reset]);
  return confirmed ? null : error;
}

type ArchiveTarget = { archived: boolean };
type Outcome = "saved" | "changed" | "uncertain";

// Keep the write outcome through any number of failed read retries. A
// successful read or a new write ends that recovery attempt.
export function useRefreshOutcome(readError: () => Error | null | undefined) {
  const [outcome, setOutcome] = useState<Outcome>();
  if (outcome && !readError()) setOutcome(undefined);
  return {
    outcome,
    record: (next?: Outcome) => setOutcome(next && readError() ? next : undefined),
  };
}

export function useArchiveAction<Row extends ArchiveTarget>({
  save,
  refresh,
  readError,
  observed,
  afterAction,
}: {
  save: (row: Row) => Promise<unknown>;
  refresh: (row: Row) => Promise<unknown>;
  readError: () => Error | null | undefined;
  observed: (row: Row) => boolean | undefined;
  afterAction: () => void;
}) {
  const recovery = useRefreshOutcome(readError);
  const busy = useRef<{ row: Row } | null>(null);
  const action = useMutation({
    retry: false,
    mutationFn: ({ row }: { row: Row }) => save(row),
    onMutate: () => recovery.record(),
    onSettled: async (_receipt, error, { row }) => {
      if (error) {
        if (!isArchiveConflict(error) && !isUnconfirmedMutation(error)) return;
        await refresh(row);
      }
      recovery.record(
        !error ? "saved" : isArchiveConflict(error) ? "changed" : "uncertain",
      );
    },
  });
  // Wait for the settled commit. A promise callback can run while rows are
  // still disabled or before a removed row has left the table.
  useLayoutEffect(() => {
    if (busy.current === action.variables && (action.isSuccess || action.isError)) {
      busy.current = null;
      afterAction();
    }
  }, [action.variables, action.isSuccess, action.isError, afterAction]);
  const guard: TabCloseGuard = () => (busy.current ? "pending" : undefined);
  useTabCloseGuard(guard);
  useDesktopHistoryGuard(guard);
  const target = action.variables?.row;
  const error = useArchiveError(
    action.error,
    target && !target.archived,
    target && !readError() ? observed(target) : undefined,
    action.reset,
  );
  return {
    pending: action.isPending,
    dismiss: action.reset,
    run(row: Row) {
      if (busy.current) return;
      busy.current = { row };
      action.mutate(busy.current);
    },
    outcome: recovery.outcome,
    notice: error ? (
      <ErrorNotice
        error={error}
        title={
          isArchiveConflict(error)
            ? "Archive status changed"
            : "Archive change could not be confirmed"
        }
      />
    ) : null,
  };
}
