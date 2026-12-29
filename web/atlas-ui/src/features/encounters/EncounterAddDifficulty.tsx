import {
  compareEncounterAddition,
  type addEncounterRecordParticipant,
} from "../../api/atlasApi";
import { referenceQueryMeta } from "../../shared/queries/referenceQueries";
import { isSharedFailure } from "../../shared/feedback/errorMessages";
import { encounterKeys } from "../../shared/queries/savedQueries";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, theme } from "antd";
import type { FormInstance } from "antd";
import { useEffect, useState } from "react";
import type {
  AddEncounterRecordParticipantRequest,
  CreatureScenarioContext,
  EncounterDifficultyAddition,
  EncounterParticipantVariantView,
  EncounterDifficultyView,
} from "../../generated/atlas";
import { difficultySummary } from "./EncounterDifficulty";
import { EncounterDifficultyMeter } from "./EncounterDifficultyMeter";

export type EncounterRecordAddForm = {
  quantity?: number | null;
  adjustment?: EncounterParticipantVariantView;
};

export type ReviewedRecordCommand = Parameters<typeof addEncounterRecordParticipant>[1];

export function encounterRecordAddition(
  recordKey: string,
  creature: boolean,
  form: FormInstance<EncounterRecordAddForm>,
  scenario?: CreatureScenarioContext,
): EncounterDifficultyAddition {
  const quantity = form.getFieldValue("quantity");
  const addition: EncounterDifficultyAddition = {
    record_ref: recordKey,
    quantity: quantity === undefined ? 1 : (quantity ?? Number.NaN),
    participant_variant:
      creature && form.isFieldTouched("adjustment")
        ? (form.getFieldValue("adjustment") ?? null)
        : null,
  };
  if (scenario) addition.creature_scenario = scenario;
  return addition;
}

export function recordAdditionRequest({
  participant_variant,
  ...addition
}: EncounterDifficultyAddition): AddEncounterRecordParticipantRequest {
  return {
    ...addition,
    request_id: crypto.randomUUID(),
    ...(participant_variant === null ? {} : { participant_variant }),
  };
}

/** A preview can be displayed while stale. Only a successful comparison
 * for the exact current draft can produce a new command. */
export function useEncounterAddition({
  encounterKey,
  revision,
  artifactGeneration,
  addition,
  recordName,
  disabled,
}: {
  encounterKey?: string;
  revision?: number;
  artifactGeneration?: string | null;
  addition: EncounterDifficultyAddition | null;
  recordName: string;
  disabled: boolean;
}) {
  const valid =
    !!addition &&
    Number.isInteger(addition.quantity) &&
    addition.quantity >= 1 &&
    addition.quantity <= 50;
  const fingerprint = JSON.stringify(addition);
  const [debounced, setDebounced] = useState({
    key: addition?.record_ref,
    fingerprint,
  });
  const key = addition?.record_ref;
  useEffect(() => {
    const timer = setTimeout(() => setDebounced({ key, fingerprint }), 125);
    return () => clearTimeout(timer);
  }, [key, fingerprint]);
  const settled = debounced.key !== key || fingerprint === debounced.fingerprint;
  const enabled = Boolean(encounterKey && valid && settled && !disabled);
  const request = {
    ...(revision !== undefined && { expected_revision: revision }),
    ...(artifactGeneration && { expected_artifact_generation: artifactGeneration }),
    addition: addition!,
  };
  const client = useQueryClient();
  const queryKey = [...encounterKeys.comparisons(encounterKey), request];
  const preview = useQuery({
    meta: referenceQueryMeta,
    queryKey,
    staleTime: 0,
    queryFn: async ({ signal }) => {
      const comparison = await compareEncounterAddition(encounterKey!, request, signal);
      signal.throwIfAborted();
      if (
        comparison.encounter_key !== encounterKey ||
        comparison.record_key !== request.addition.record_ref ||
        (revision !== undefined && comparison.revision !== revision) ||
        (artifactGeneration && comparison.artifact_generation !== artifactGeneration) ||
        (addition?.creature_scenario && !comparison.projected.prepared_creature_choice)
      )
        throw new Error("The encounter addition changed. Review it again.");
      return { comparison, addition: request.addition, name: recordName };
    },
    enabled,
    retry: false,
  });
  const received = valid && settled ? preview.data : undefined;
  const reviewed =
    enabled && preview.isSuccess && !preview.isFetching ? received : undefined;
  function commandFor(
    current: EncounterDifficultyAddition | null,
  ): ReviewedRecordCommand | null {
    const state = client.getQueryState(queryKey);
    if (
      !reviewed ||
      state?.data !== reviewed ||
      state.status !== "success" ||
      state.isInvalidated ||
      state.fetchStatus !== "idle" ||
      !current ||
      JSON.stringify(current) !== JSON.stringify(reviewed.addition)
    )
      return null;
    const { revision, artifact_generation, projected } = reviewed.comparison;
    const command = recordAdditionRequest(current);
    if (current.creature_scenario && projected.prepared_creature_choice) {
      command.creature_scenario = {
        ...current.creature_scenario,
        expected: projected.prepared_creature_choice,
      };
    }
    return {
      ...command,
      expected_revision: revision,
      expected_artifact_generation: artifact_generation,
    };
  }
  return {
    preview,
    addition,
    valid,
    settled,
    received,
    ready: !!reviewed,
    commandFor,
    identity: JSON.stringify([encounterKey, revision, artifactGeneration]),
  };
}

export function EncounterAddDifficulty({
  review,
  value: saved,
  refreshBasis,
}: {
  review: ReturnType<typeof useEncounterAddition>;
  value?: EncounterDifficultyView;
  refreshBasis?: () => Promise<void>;
}) {
  const { token } = theme.useToken();
  const { preview, addition, valid, settled, received, identity } = review;
  const selectedRecordKey = addition?.record_ref;
  const [retained, setRetained] = useState<{
    identity: string;
    data: typeof preview.data;
  }>();
  if (received && (retained?.identity !== identity || retained.data !== received))
    setRetained({ identity, data: received });
  const shown = selectedRecordKey
    ? (received ?? (retained?.identity === identity ? retained.data : undefined))
    : undefined;
  const value = shown?.comparison.current ?? saved;
  const display = shown?.comparison.projected ?? value;
  const error = valid && settled ? preview.error : null;
  const pending = valid && (!settled || preview.isFetching);
  const requestIdentity = JSON.stringify([identity, addition]);
  const [feedback, setFeedback] = useState({
    identity: requestIdentity,
    pending,
    slow: false,
  });
  if (feedback.identity !== requestIdentity || feedback.pending !== pending)
    setFeedback({ identity: requestIdentity, pending, slow: false });
  useEffect(() => {
    // Typing debounce is not a slow request. Keep the entire last scenario
    // unchanged for quick replacements, including its caption.
    if (!pending || !settled) return;
    const timer = setTimeout(
      () =>
        setFeedback((current) =>
          current.identity === requestIdentity && current.pending
            ? { ...current, slow: true }
            : current,
        ),
      200,
    );
    return () => clearTimeout(timer);
  }, [pending, requestIdentity, settled]);
  const slowPending = pending && feedback.identity === requestIdentity && feedback.slow;
  if (!value || !display)
    return (
      <div role="status" className="encounter-add-difficulty">
        {error ? (
          <>
            Encounter difficulty could not load.{" "}
            {!isSharedFailure(error) && (
              <Button
                size="small"
                onClick={() => void (refreshBasis ? refreshBasis() : preview.refetch())}
              >
                Retry
              </Button>
            )}
          </>
        ) : valid ? (
          "Preparing addition…"
        ) : (
          "Enter quantity 1–50"
        )}
      </div>
    );
  const scenario = shown ? `${shown.addition.quantity} × ${shown.name}` : null;
  const context = error
    ? `Update failed · ${scenario ? `previous: ${scenario}` : "current encounter"}`
    : addition && !valid
      ? "Enter quantity 1–50 · previous preview"
      : slowPending
        ? "Updating…"
        : scenario
          ? `After adding ${scenario}`
          : "Current encounter";
  return (
    <section
      className="encounter-add-difficulty"
      aria-label="Encounter difficulty preview"
      aria-busy={pending}
    >
      <div
        className="encounter-add-difficulty__heading"
        role="status"
        style={{ minHeight: token.controlHeightSM }}
      >
        <span>
          <span>Current encounter</span> · <strong>{difficultySummary(value)}</strong>
        </span>
        {(!selectedRecordKey || shown || pending || error || (addition && !valid)) && (
          <span className="encounter-add-difficulty__context">
            <span title={context}>
              {selectedRecordKey ? context : "No creature or hazard selected"}
            </span>
            {shown && (
              <>
                {" "}
                · <strong>{difficultySummary(display)}</strong>
              </>
            )}
          </span>
        )}
        {error && !isSharedFailure(error) && (
          <Button
            size="small"
            onClick={() => void (refreshBasis ? refreshBasis() : preview.refetch())}
          >
            Retry
          </Button>
        )}
      </div>
      <EncounterDifficultyMeter
        value={display.total_xp == null ? value : display}
        current={value}
        compact
      />
    </section>
  );
}
