import { readEncounterReview } from "./reviewSnapshot";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { persistentReviewQuery } from "./usePersistentReview";
import { conditionLifecycleQuery } from "./conditionLifecycleQuery";
import type {
  AdvanceEncounterTurnView,
  ConditionTurnEvent,
  EncounterTurnBoundaryView,
  RollOutcome,
} from "../../generated/atlas";
import { useEffect, useRef, useState } from "react";
import { encounterKeys } from "../../shared/queries/savedQueries";
import type { EncounterDetailView } from "../../generated/atlas";
import { getEncounterTurnReview } from "../../api/atlasApi";
import type {
  EncounterMutationCommand,
  useEncounterMutations,
} from "./useEncounterMutations";

type CommittedAdvance = { receipt: AdvanceEncounterTurnView; refreshed: boolean };

/** One notification for the completed turn boundary; closing has no gameplay effect. */
export function useEncounterTurnReview({
  encounterRef,
  enabled = true,
  mutations,
  onAdvance,
  expectedRevision,
  generation = null,
  onFinish,
  onPresent,
}: {
  encounterRef: string;
  enabled?: boolean;
  expectedRevision: number;
  generation?: string | null;
  mutations: ReturnType<typeof useEncounterMutations>;
  onAdvance: (expectedRevision: number) => Promise<CommittedAdvance | undefined>;
  onFinish?: () => void;
  onPresent?: (participantKey: string, event: ConditionTurnEvent) => void;
}) {
  const client = useQueryClient();
  const reviewOptions = (revision: number) => ({
    queryKey: ["encounter-turn-review", encounterRef, revision.toString()],
    queryFn: ({ signal }: { signal: AbortSignal }) =>
      readEncounterReview(client, encounterRef, revision, undefined, () =>
        getEncounterTurnReview(encounterRef, signal, revision),
      ),
    staleTime: 1_000,
    retry: false,
  });
  const [preparing, setPreparing] = useState(false);
  const [open, setOpen] = useState(false);
  const [event, setEvent] = useState<ConditionTurnEvent>("end");
  const [nextStart, setNextStart] = useState<string | null>(null);
  const [boundaryKey, setBoundaryKey] = useState<string>();
  const [contextKey, setContextKey] = useState(0);
  const [readError, setReadError] = useState<Error | null>(null);
  const [receipt, setReceipt] = useState("");
  const [outcomes, setOutcomes] = useState<RollOutcome[]>([]);
  const active = useRef(true);
  const advancing = useRef(false);
  const unseen = useRef<{
    receipt: AdvanceEncounterTurnView;
    waitingForEncounter: boolean;
    followedAfterReadFailure: boolean;
  } | null>(null);
  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
      unseen.current = null;
    };
  }, []);
  const review = useQuery({
    ...reviewOptions(expectedRevision),
    enabled,
    placeholderData: (previous, query) =>
      query?.queryKey[1] === encounterRef ? previous : undefined,
  });
  const presentUnseen = async (
    data: import("../../generated/atlas").EncounterTurnReviewView,
  ) => {
    const pending = unseen.current;
    if (!pending || pending.waitingForEncounter) return;
    if (data.encounter_key !== pending.receipt.encounter_key) return;
    const confirmedKey = pending.receipt.boundary_key;
    const outgoing =
      data.outgoing?.boundary_key === confirmedKey ? data.outgoing : undefined;
    const incoming =
      data.incoming?.boundary_key === confirmedKey ? data.incoming : undefined;
    const meaningful = (boundary?: EncounterTurnBoundaryView) =>
      !!boundary &&
      (boundary.reminders.length > 0 || boundary.persistent_damage_groups.length > 0);
    const first = meaningful(outgoing)
      ? outgoing
      : meaningful(incoming)
        ? incoming
        : undefined;
    if (!first) {
      unseen.current = null;
      if (!pending.followedAfterReadFailure) onFinish?.();
      return;
    }
    const owner = client.getQueryData<EncounterDetailView>(
      encounterKeys.detail(encounterRef),
    );
    const currentGeneration = owner ? (owner.artifact_generation ?? null) : generation;
    const reads: Promise<unknown>[] = [];
    if (
      outgoing &&
      !outgoing.participant_removed &&
      outgoing.persistent_damage_groups.length
    )
      reads.push(
        client.fetchQuery(
          persistentReviewQuery(
            encounterRef,
            outgoing.participant_key,
            data.expected_revision,
            outgoing.boundary_key,
            currentGeneration,
          ),
        ),
      );
    for (const participantKey of new Set(
      (outgoing?.reminders ?? [])
        .filter((r) => r.kind === "condition_recovery")
        .map((r) => r.participant_key),
    )) {
      reads.push(
        client.fetchQuery(
          conditionLifecycleQuery(
            encounterRef,
            participantKey,
            data.expected_revision,
            outgoing!.boundary_key,
            currentGeneration,
          ),
        ),
      );
    }
    await Promise.allSettled(reads);
    if (!active.current || unseen.current !== pending) return;
    unseen.current = null;
    setNextStart(
      first.event === "end" && meaningful(incoming) ? incoming!.boundary_key : null,
    );
    onPresent?.(first.participant_key, first.event);
    setContextKey((value) => value + 1);
    setBoundaryKey(first.boundary_key);
    setEvent(first.event);
    setOpen(true);
  };
  const refresh = async (afterAdvance = false) => {
    try {
      // The runner may already have rebound to the new revision. Share that
      // request even when the command captured an earlier render.
      const canonical = client.getQueryData<EncounterDetailView>(
        encounterKeys.detail(encounterRef),
      );
      const options = reviewOptions(canonical?.revision ?? expectedRevision);
      if (afterAdvance && !canonical)
        await client.cancelQueries({ queryKey: options.queryKey, exact: true });
      const data = await client.fetchQuery({
        ...options,
        staleTime: canonical && afterAdvance ? options.staleTime : 0,
      });
      if (active.current) {
        setReadError(null);
        await presentUnseen(data);
      }
      return data;
    } catch (cause) {
      if (active.current) {
        setReadError(
          cause instanceof Error ? cause : new Error("Could not load turn reminders."),
        );
        const pending = unseen.current;
        if (
          pending &&
          !pending.waitingForEncounter &&
          !pending.followedAfterReadFailure
        ) {
          pending.followedAfterReadFailure = true;
          onFinish?.();
        }
      }
      return undefined;
    }
  };
  const resumeAfterEncounterRefresh = (encounterKey: string) => {
    const pending = unseen.current;
    if (!active.current || pending?.receipt.encounter_key !== encounterKey)
      return false;
    pending.waitingForEncounter = false;
    void refresh(true);
    return true;
  };
  const begin = async () => {
    if (mutations.pending || advancing.current) return;
    advancing.current = true;
    unseen.current = null;
    setNextStart(null);
    setPreparing(true);
    setOpen(false);
    setBoundaryKey(undefined);
    setReceipt("");
    setOutcomes([]);
    try {
      const advance = await onAdvance(expectedRevision);
      if (!active.current || !advance) return;
      unseen.current = {
        receipt: advance.receipt,
        waitingForEncounter: !advance.refreshed,
        followedAfterReadFailure: false,
      };
      if (advance.refreshed) await refresh(true);
    } finally {
      advancing.current = false;
      if (active.current) setPreparing(false);
    }
  };
  const execute = async (
    command: EncounterMutationCommand,
    savedMessage = "",
  ): Promise<Awaited<ReturnType<typeof mutations.run>>["receipt"] | undefined> => {
    try {
      const result = await mutations.run(command);
      if (!result.active || !active.current) return;
      setReceipt(savedMessage);
      const rolls =
        "roll" in result.receipt
          ? result.receipt.roll
            ? [result.receipt.roll]
            : []
          : "groups" in result.receipt
            ? result.receipt.groups.flatMap((group) => (group.roll ? [group.roll] : []))
            : [];
      // Persistent outcomes belong to their damage section/recovery popover.
      if (
        rolls.length &&
        command.kind !== "persistent-damage" &&
        command.kind !== "persistent-recovery"
      ) {
        setOutcomes((previous) => [...previous, ...rolls]);
      }
      if (result.refreshed) await refresh(true);
      return result.receipt;
    } catch (error) {
      const current = await mutations.retryRefresh();
      if (current && active.current) await refresh(true);
      throw error;
    }
  };
  return {
    open,
    event,
    hasNext: event === "end" && nextStart !== null,
    preparing,
    contextKey,
    boundaryKey,
    begin,
    resumeAfterEncounterRefresh,
    execute,
    refresh,
    receipt,
    outcomes,
    data: review.data,
    error: readError ?? review.error,
    loading: review.isFetching || review.isPlaceholderData,
    placeholder: review.isPlaceholderData,
    close: () => {
      if (!open) return;
      unseen.current = null;
      const incoming = review.data?.incoming;
      if (event === "end" && nextStart && incoming?.boundary_key === nextStart) {
        setNextStart(null);
        onPresent?.(incoming.participant_key, incoming.event);
        setEvent("start");
        setBoundaryKey(incoming.boundary_key);
        setContextKey((value) => value + 1);
        setReceipt("");
        setOutcomes([]);
        return;
      }
      setNextStart(null);
      onFinish?.();
      setOpen(false);
      setBoundaryKey(undefined);
    },
  };
}
