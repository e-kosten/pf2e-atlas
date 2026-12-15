import { isArchiveConflict } from "../directory/archiveAction";
import { setEncounterArchived } from "./encounterSummary";
import {
  useDesktopHistoryGuard,
  useTabCloseGuard,
  type TabCloseGuard,
} from "../../app/DesktopTabContext";
import { isArtifactGenerationChanged } from "../../shared/queries/referenceQueries";
import { conditionEventPreviewKey } from "./useConditionEventPreview";
import { savedEditConflictFields } from "../../shared/feedback/savedEditConflict";
import { isUnconfirmedMutation } from "../../api/apiError";
import { userErrorMessage } from "../../shared/feedback/errorMessages";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import {
  applyEncounterRecovery,
  setEncounterDifficulty,
  previewEncounterDifficulty,
  previewEncounterRecovery,
  updateTurnResources,
  updateEncounterAbilityState,
  updateEncounterManualTracker,
  updateEncounterAdjustment,
  applyEncounterHpAction,
  applyEncounterConditionLifecycle,
  rollInitiative,
  applyEncounterSpellAction,
  advanceEncounterTurn,
  addEncounterInitiativeEntry,
  addEncounterManualParticipant,
  addEncounterParty,
  addEncounterParticipantCondition,
  addEncounterRecordParticipant,
  AtlasApiError,
  deleteEncounter,
  getEncounter,
  getEncounterSettings,
  removeEncounterParticipant,
  removeEncounterParticipantCondition,
  reorderEncounterParticipant,
  setEncounterTurn,
  setEncounterLifeSettings,
  recoverEncounterPersistentDamage,
  applyEncounterPersistentDamage,
  resolveEncounterDrainedConsequence,
  resolveEncounterHpLifecycle,
  previewEncounterConditionAdd,
  previewEncounterConditionUpdate,
  updateEncounter,
  updateEncounterParticipant,
  updateEncounterParticipantCondition,
} from "../../api/atlasApi";
import type {
  ApplyEncounterHpActionRequest,
  EncounterSettingsView,
  AddEncounterInitiativeEntryRequest,
  AddEncounterManualParticipantRequest,
  AddEncounterParticipantConditionRequest,
  AddEncounterRecordParticipantRequest,
  ReorderEncounterParticipantRequest,
  UpdateEncounterParticipantConditionRequest,
  UpdateEncounterParticipantEdit,
  UpdateEncounterRequest,
} from "../../generated/atlas";

export type EncounterMutationCommand =
  | {
      kind: "gm-adjustment";
      participantKey: string;
      request: Omit<
        import("../../generated/atlas").EncounterAdjustmentRequest,
        "request_id"
      >;
    }
  | {
      kind: "manual-tracker";
      participantKey: string;
      request: Omit<
        import("../../generated/atlas").UpdateEncounterManualTrackerRequest,
        "request_id"
      >;
    }
  | {
      kind: "recovery";
      request: import("../../generated/atlas").ApplyEncounterRecoveryRequest;
    }
  | {
      kind: "ability-state";
      participantKey: string;
      request: Omit<
        import("../../generated/atlas").UpdateEncounterAbilityStateRequest,
        "request_id"
      >;
    }
  | {
      kind: "turn-resources";
      participantKey: string;
      request: Omit<
        import("../../generated/atlas").UpdateTurnResourcesRequest,
        "request_id"
      >;
    }
  | {
      kind: "condition-lifecycle";
      request: Omit<
        import("../../generated/atlas").ApplyConditionLifecycleRequest,
        "request_id"
      >;
    }
  | {
      kind: "resolve-hp-lifecycle";
      request: Omit<
        import("../../generated/atlas").ResolveEncounterHpLifecycleRequest,
        "request_id"
      >;
    }
  | {
      kind: "initiative";
      request: import("../../generated/atlas").RollInitiativeRequest;
    }
  | {
      kind: "spell";
      participantKey: string;
      request: import("../../generated/atlas").ApplyEncounterSpellActionRequest;
    }
  | {
      kind: "hp";
      participantKey: string;
      request: Omit<ApplyEncounterHpActionRequest, "request_id">;
    }
  | {
      kind: "difficulty";
      request: import("../../generated/atlas").SetEncounterDifficultyRequest;
    }
  | { kind: "archive"; archived: boolean }
  | { kind: "metadata"; request: UpdateEncounterRequest }
  | {
      kind: "participant";
      participantKey: string;
      request: UpdateEncounterParticipantEdit;
    }
  | {
      kind: "add-record";
      encounterKey: string;
      request: AddEncounterRecordParticipantRequest;
    }
  | {
      kind: "add-party";
      request: import("../../generated/atlas").AddEncounterPartyRequest;
    }
  | { kind: "add-manual"; request: AddEncounterManualParticipantRequest }
  | {
      kind: "add-initiative-entry";
      request: Omit<AddEncounterInitiativeEntryRequest, "request_id">;
    }
  | { kind: "reorder"; request: ReorderEncounterParticipantRequest }
  | { kind: "remove"; participantKey: string }
  | { kind: "turn"; participantKey: string }
  | { kind: "advance"; expectedRevision: number }
  | {
      kind: "add-condition";
      participantKey: string;
      request: Omit<AddEncounterParticipantConditionRequest, "request_id">;
    }
  | {
      kind: "update-condition";
      participantKey: string;
      conditionId: number;
      request: Omit<UpdateEncounterParticipantConditionRequest, "request_id">;
    }
  | {
      kind: "remove-condition";
      participantKey: string;
      conditionId: number;
      expectedRevision: number;
    }
  | {
      kind: "life-settings";
      participantKey: string;
      request: Omit<
        import("../../generated/atlas").SetEncounterLifeSettingsRequest,
        "request_id"
      >;
    }
  | {
      kind: "persistent-recovery";
      request: Omit<
        import("../../generated/atlas").RecoverPersistentDamageRequest,
        "request_id"
      >;
    }
  | {
      kind: "resolve-drained";
      request: Omit<
        import("../../generated/atlas").ResolveDrainedConsequenceRequest,
        "request_id"
      >;
    }
  | {
      kind: "persistent-damage";
      request: Omit<
        import("../../generated/atlas").ApplyPersistentDamageRequest,
        "request_id"
      >;
    }
  | { kind: "delete" };

export function isEncounterConflict(error: unknown): boolean {
  return (
    error instanceof AtlasApiError &&
    (error.appError?.code === "encounter_participant_conflict" ||
      error.appError?.code === "encounter_turn_conflict")
  );
}

export function useEncounterMutations(encounterRef: string, encounterKey?: string) {
  return useEncounterMutationState(
    encounterKey ?? encounterRef,
    "encounter",
    getEncounter,
  );
}

export function useEncounterSettingsMutations(encounterKey: string) {
  return useEncounterMutationState(
    encounterKey,
    "encounter-settings",
    getEncounterSettings,
  );
}

function useEncounterMutationState<View extends EncounterSettingsView>(
  currentRef: string,
  cache: "encounter" | "encounter-settings",
  read: (key: string) => Promise<View>,
) {
  const queryClient = useQueryClient();
  const inFlight = useRef(false);
  const eventRequests = useRef(new Map<string, { identity: string; id: string }>());
  const commandIdentity = (command: EncounterMutationCommand) =>
    command.kind === "add-initiative-entry"
      ? JSON.stringify({ ...command.request, expected_revision: undefined })
      : JSON.stringify(command);
  const requestSlot = (command: EncounterMutationCommand) => {
    switch (command.kind) {
      case "add-condition":
        return `${command.kind}:${command.participantKey}`;
      case "update-condition":
        return `${command.kind}:${command.participantKey}:${command.conditionId}`;
      case "remove-condition":
        return `${command.kind}:${command.participantKey}:${command.conditionId}`;
      case "turn-resources":
        return `${command.kind}:${command.participantKey}`;
      case "hp":
        return `${command.kind}:${command.participantKey}`;
      case "life-settings":
        return `${command.kind}:${command.participantKey}`;
      case "condition-lifecycle":
        return `${command.kind}:${command.request.participant_key}:${command.request.action.kind}`;
      case "persistent-damage":
        return `${command.kind}:${command.request.participant_key}`;
      case "persistent-recovery":
        return `${command.kind}:${command.request.participant_key}:${command.request.episode_id}`;
      case "resolve-hp-lifecycle":
      case "resolve-drained":
        return `${command.kind}:${command.request.consequence_key}`;
      default:
        return command.kind;
    }
  };
  const eventRequestId = (command: EncounterMutationCommand) => {
    const identity = commandIdentity(command);
    const slot = requestSlot(command);
    let retained = eventRequests.current.get(slot);
    if (retained?.identity !== identity) {
      retained = { identity, id: crypto.randomUUID() };
      eventRequests.current.set(slot, retained);
    }
    return retained.id;
  };
  const active = useRef(true);
  useEffect(() => {
    active.current = true;
    return () => {
      active.current = false;
    };
  }, []);
  const [refreshError, setRefreshError] = useState<Error | null>(null);
  const refreshSucceeded = useRef(true);
  const [refreshOrigin, setRefreshOrigin] = useState<
    "saved" | "conflict" | "metadata-conflict" | "uncertain"
  >("saved");
  const [refreshing, setRefreshing] = useState(false);
  const refreshKey = useRef<string | undefined>(undefined);
  const refreshedView = useRef<View | undefined>(undefined);
  const refresh = async (key = refreshKey.current ?? currentRef) => {
    await queryClient.invalidateQueries({ queryKey: ["encounters"] });
    const siblingCache = cache === "encounter" ? "encounter-settings" : "encounter";
    await queryClient.invalidateQueries({ queryKey: [siblingCache, key], exact: true });
    await queryClient.cancelQueries({ queryKey: [cache, key], exact: true });
    const view = await queryClient.fetchQuery({
      queryKey: [cache, key],
      queryFn: () => read(key),
      staleTime: 0,
      retry: false,
    });
    setRefreshError(null);
    return view;
  };
  const attemptRefresh = async (encounterKey?: string) => {
    try {
      refreshedView.current = await refresh(encounterKey);
      refreshSucceeded.current = true;
      return refreshedView.current;
    } catch (error) {
      refreshSucceeded.current = false;
      refreshedView.current = undefined;
      setRefreshError(
        error instanceof Error ? error : new Error("Encounter refresh failed"),
      );
    }
  };
  const mutation = useMutation({
    retry: false,
    mutationFn: (
      command: EncounterMutationCommand,
    ): Promise<
      | import("../../generated/atlas").EncounterMutationView
      | import("../../generated/atlas").AdvanceEncounterTurnView
      | import("../../generated/atlas").InitiativeRollView
      | import("../../generated/atlas").PersistentRecoveryResultView
      | import("../../generated/atlas").PersistentDamageResultView
      | import("../../generated/atlas").ConditionLifecycleResultView
    > => {
      switch (command.kind) {
        case "recovery":
          return applyEncounterRecovery(currentRef, command.request);
        case "gm-adjustment":
          return updateEncounterAdjustment(currentRef, command.participantKey, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "manual-tracker":
          return updateEncounterManualTracker(currentRef, command.participantKey, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "ability-state":
          return updateEncounterAbilityState(currentRef, command.participantKey, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "turn-resources":
          return updateTurnResources(currentRef, command.participantKey, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "initiative":
          return rollInitiative(currentRef, command.request);
        case "spell":
          return applyEncounterSpellAction(
            currentRef,
            command.participantKey,
            command.request,
          );
        case "hp":
          return applyEncounterHpAction(currentRef, command.participantKey, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "difficulty":
          return setEncounterDifficulty(currentRef, command.request);
        case "archive":
          return setEncounterArchived(currentRef, command.archived);
        case "metadata":
          return updateEncounter(currentRef, command.request);
        case "participant":
          return updateEncounterParticipant(
            currentRef,
            command.participantKey,
            command.request,
          );
        case "add-record":
          return addEncounterRecordParticipant(command.encounterKey, command.request);
        case "add-party":
          return addEncounterParty(currentRef, command.request);
        case "add-initiative-entry":
          return addEncounterInitiativeEntry(currentRef, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "add-manual":
          return addEncounterManualParticipant(currentRef, command.request);
        case "reorder":
          return reorderEncounterParticipant(currentRef, command.request);
        case "remove":
          return removeEncounterParticipant(currentRef, command.participantKey);
        case "advance":
          return advanceEncounterTurn(currentRef, {
            request_id: eventRequestId(command),
            expected_revision: command.expectedRevision,
          });
        case "turn":
          return setEncounterTurn(currentRef, {
            participant_key: command.participantKey,
          });
        case "add-condition":
          return addEncounterParticipantCondition(currentRef, command.participantKey, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "update-condition":
          return updateEncounterParticipantCondition(
            currentRef,
            command.participantKey,
            command.conditionId,
            { ...command.request, request_id: eventRequestId(command) },
          );
        case "remove-condition":
          return removeEncounterParticipantCondition(
            currentRef,
            command.participantKey,
            command.conditionId,
            {
              request_id: eventRequestId(command),
              expected_encounter_revision: command.expectedRevision,
              intent: "remove_effect",
            },
          );
        case "condition-lifecycle":
          return applyEncounterConditionLifecycle(currentRef, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "life-settings":
          return setEncounterLifeSettings(currentRef, command.participantKey, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "persistent-damage":
          return applyEncounterPersistentDamage(currentRef, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "persistent-recovery":
          return recoverEncounterPersistentDamage(currentRef, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "resolve-hp-lifecycle":
          return resolveEncounterHpLifecycle(currentRef, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "resolve-drained":
          return resolveEncounterDrainedConsequence(currentRef, {
            ...command.request,
            request_id: eventRequestId(command),
          });
        case "delete":
          return deleteEncounter(currentRef);
      }
    },
    onSuccess: async (receipt, command) => {
      if (
        eventRequests.current.get(requestSlot(command))?.identity ===
        commandIdentity(command)
      )
        eventRequests.current.delete(requestSlot(command));
      if (["persistent-damage", "persistent-recovery"].includes(command.kind))
        await queryClient.invalidateQueries({
          queryKey: ["persistent-review", currentRef],
        });
      await queryClient.invalidateQueries({ queryKey: ["hp-lifecycle", currentRef] });
      refreshKey.current = receipt.encounter_key;
      setRefreshOrigin("saved");
      refreshSucceeded.current = true;
      if (command.kind === "delete") {
        queryClient.removeQueries({
          queryKey: ["encounter-settings", receipt.encounter_key],
          exact: true,
        });
        queryClient.removeQueries({
          queryKey: ["encounter", receipt.encounter_key],
          exact: true,
        });
        await queryClient.invalidateQueries({ queryKey: ["encounters"] });
      } else {
        await attemptRefresh(receipt.encounter_key);
      }
    },
    onError: async (error, command) => {
      if (
        (command.kind === "add-condition" || command.kind === "update-condition") &&
        isArtifactGenerationChanged(error)
      ) {
        await queryClient.invalidateQueries({ queryKey: conditionEventPreviewKey });
      }
      if (command.kind === "gm-adjustment" && isArtifactGenerationChanged(error))
        await queryClient.invalidateQueries({
          queryKey: ["encounter-adjustment-preview"],
        });
      const conflict =
        (command.kind === "archive" && isArchiveConflict(error)) ||
        isEncounterConflict(error) ||
        (command.kind === "gm-adjustment" && isArtifactGenerationChanged(error));
      const uncertain =
        (command.kind === "archive" ||
          command.kind === "initiative" ||
          command.kind === "recovery" ||
          command.kind === "add-initiative-entry") &&
        isUnconfirmedMutation(error);
      if (conflict || uncertain) {
        setRefreshOrigin(
          uncertain
            ? "uncertain"
            : command.kind === "archive"
              ? "metadata-conflict"
              : "conflict",
        );
        await attemptRefresh();
      }
    },
  });
  const previewRecovery = async (
    request: import("../../generated/atlas").PreviewEncounterRecoveryRequest,
    signal?: AbortSignal,
  ) => {
    try {
      return await previewEncounterRecovery(currentRef, request, signal);
    } catch (error) {
      if (isEncounterConflict(error)) {
        setRefreshOrigin("conflict");
        await attemptRefresh();
      }
      throw error;
    }
  };
  const previewDifficulty = async (
    request: import("../../generated/atlas").PreviewEncounterDifficultyRequest,
  ) => {
    try {
      return await previewEncounterDifficulty(currentRef, request);
    } catch (error) {
      if (isEncounterConflict(error)) {
        setRefreshOrigin("conflict");
        await attemptRefresh();
      }
      throw error;
    }
  };
  const previewCondition = async (
    participantKey: string,
    request: import("./useConditionEventPreview").ConditionEventInput,
  ) => {
    try {
      if ("condition_id" in request) {
        const { condition_id: conditionId, ...body } = request;
        return await previewEncounterConditionUpdate(
          currentRef,
          participantKey,
          conditionId,
          {
            ...body,
            request_id: crypto.randomUUID(),
          },
        );
      }
      const { participant_key: _participantKey, ...body } = request;
      return await previewEncounterConditionAdd(currentRef, participantKey, {
        ...body,
        request_id: crypto.randomUUID(),
      });
    } catch (error) {
      if (isEncounterConflict(error)) {
        setRefreshOrigin("conflict");
        await attemptRefresh();
      }
      throw error;
    }
  };
  const run = async (command: EncounterMutationCommand) => {
    if (inFlight.current || !refreshSucceeded.current) {
      throw new Error("Wait for the encounter to refresh before editing again.");
    }
    inFlight.current = true;
    try {
      const receipt = await mutation.mutateAsync(command);
      return {
        receipt,
        refreshed: refreshSucceeded.current,
        active: active.current,
        view: refreshedView.current,
      };
    } finally {
      inFlight.current = false;
    }
  };
  const retryRefresh = async () => {
    if (inFlight.current) return;
    inFlight.current = true;
    setRefreshing(true);
    try {
      return await attemptRefresh();
    } finally {
      inFlight.current = false;
      setRefreshing(false);
    }
  };
  const refreshMetadataConflict = () => {
    refreshKey.current = currentRef;
    setRefreshOrigin("metadata-conflict");
    return retryRefresh();
  };
  const guard: TabCloseGuard = () => (inFlight.current ? "pending" : undefined);
  useTabCloseGuard(guard);
  useDesktopHistoryGuard(guard);
  const conflict = isEncounterConflict(mutation.error);
  const metadataConflict =
    mutation.variables?.kind === "metadata" &&
    savedEditConflictFields(mutation.error) !== null;
  return {
    run,
    previewCondition,
    previewDifficulty,
    previewRecovery,
    pending: mutation.isPending || refreshing,
    error: mutation.error,
    errorKind: mutation.variables?.kind,
    clearArchiveError: mutation.reset,
    archiveTarget:
      mutation.variables?.kind === "archive" ? mutation.variables.archived : undefined,
    errorMessage: metadataConflict
      ? undefined
      : conflict
        ? "Encounter changed. Review the refreshed values before retrying your edit."
        : mutation.error
          ? userErrorMessage(mutation.error)
          : undefined,
    refreshError,
    metadataRefreshFailed: !!refreshError && refreshOrigin === "metadata-conflict",
    refreshOutcome:
      refreshOrigin === "conflict" || refreshOrigin === "metadata-conflict"
        ? ("changed" as const)
        : refreshOrigin,
    refreshMessage:
      refreshOrigin === "saved"
        ? "Saved, but the encounter could not refresh"
        : refreshOrigin === "uncertain"
          ? "Change could not be confirmed and the encounter could not refresh"
          : refreshOrigin === "metadata-conflict"
            ? "Encounter changed; current settings could not load"
            : "Participant changed; current encounter could not load",
    retryRefresh,
    refreshMetadataConflict,
    clearSettingsError: () => {
      if (mutation.variables?.kind === "metadata" && mutation.error && !refreshError)
        mutation.reset();
    },
  };
}
