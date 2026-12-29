import { readEncounterReview } from "./reviewSnapshot";
import { useRouter } from "@tanstack/react-router";
import { AtlasTooltip } from "../../shared/ui/AtlasTooltip";
import type {
  AddConditionDraft,
  UpdateConditionDraft,
} from "./useConditionEventPreview";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import { recordDestination } from "../../app/destinations";
import { useQuery } from "@tanstack/react-query";
import { getEncounterConditionConsequences } from "../../api/atlasApi";
import { useConditionRecoveryControls } from "./EncounterConditionLifecycle";
import { conditionUpdate } from "./conditionDraft";
import { EncounterRowAction } from "./EncounterRowAction";
import { EncounterModal } from "./EncounterModal";
import { EncounterConditionConsequences } from "./EncounterConditionConsequences";
import { EncounterPersistentRecovery } from "./EncounterPersistentRecovery";
import { useConditionEventPreview } from "./useConditionEventPreview";
import { conditionDurationLabel } from "./conditionDurationLabel";
import { Pencil, Plus, X } from "lucide-react";
import { Button, ConfigProvider, Popover, Space } from "antd";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import type {
  EncounterConditionDefinitionView,
  EncounterParticipantConditionView,
  EncounterParticipantView,
} from "../../generated/atlas";
import { EncounterConditionEditor } from "./EncounterConditionEditor";
import { EncounterConditionValue } from "./EncounterConditionValue";
export function EncounterConditionControls({
  disabled,
  encounterRef,
  encounterRevision,
  pending,
  addDisabled,
  error,
  recovery,
  current,
  conditionDefinitions,
  damageTypes,
  standardRecoveryDc,
  onAddCondition,
  onAbilityState,
  onRemoveCondition,
  onRecoverPersistent,
  onResolveDrained,
  onPreviewCondition,
  onReference,
  onUpdateCondition,
  participants,
  requestedEdit,
}: {
  disabled: boolean;
  onAbilityState?: import("./EncounterAbilityControls").AbilityStateHandler;
  encounterRef: string;
  encounterRevision: number;
  pending: boolean;
  addDisabled: boolean;
  error?: string;
  recovery?: ReactNode;
  current: EncounterParticipantView;
  conditionDefinitions: EncounterConditionDefinitionView[];
  damageTypes?: Array<{
    value: string;
    label: string;
  }>;
  standardRecoveryDc?: number;
  onAddCondition: (condition: AddConditionDraft) => Promise<boolean>;
  onPreviewCondition: (
    participantKey: string,
    request: import("./useConditionEventPreview").ConditionEventInput,
  ) => Promise<import("../../generated/atlas").ConditionEventPreviewView>;
  onResolveDrained?: (
    request: Omit<
      import("../../generated/atlas").ResolveDrainedConsequenceRequest,
      "request_id"
    >,
  ) => Promise<boolean>;
  onRecoverPersistent?: (
    request: Omit<
      import("../../generated/atlas").RecoverPersistentDamageRequest,
      "request_id"
    >,
  ) => Promise<import("../../generated/atlas").PersistentRecoveryResultView>;
  onRemoveCondition: (
    participantKey: string,
    conditionId: number,
    expectedRevision: number,
  ) => Promise<boolean>;
  onUpdateCondition: (
    participantKey: string,
    condition: UpdateConditionDraft,
  ) => Promise<boolean>;
  onReference: import("../../shared/records/PreparedContent").RecordReferenceHandler;
  participants: EncounterParticipantView[];
  requestedEdit?: import("./conditionEditRequest").ConditionEditRequest;
}) {
  const atlasRouter = useRouter();
  const [actionsContainer, setActionsContainer] = useState<HTMLDivElement | null>(null);
  const editorFormId = useId();
  const preview = useConditionEventPreview(participants, (request) =>
    onPreviewCondition(current.participant_key, request),
  );
  const [editor, setEditor] = useState<
    | "add"
    | {
        conditionId: number;
        revision: number;
      }
    | null
  >(null);
  const recoveryControls = useConditionRecoveryControls();
  const conditions = recoveryControls.retainedCondition
    ? [...current.conditions, recoveryControls.retainedCondition]
    : current.conditions;
  const [recoveryContext, setRecoveryContext] = useState<{
    group: import("../../generated/atlas").PersistentDamageGroupView;
    condition?: EncounterParticipantConditionView;
  } | null>(null);
  const recoveryGroup = recoveryContext?.group;
  const visibleGroups =
    current.persistent_damage_groups.some(
      (g) => g.episode_id === recoveryGroup?.episode_id,
    ) || !recoveryGroup
      ? current.persistent_damage_groups
      : [...current.persistent_damage_groups, recoveryGroup];
  const [committed, setCommitted] = useState(false);
  if (committed && !disabled) {
    setEditor(null);
    setCommitted(false);
  }
  const [addRevision, setAddRevision] = useState(encounterRevision);
  const [submitting, setSubmitting] = useState(false);
  const handledEdit = useRef<string | undefined>(undefined);
  useEffect(() => {
    if (
      !requestedEdit ||
      requestedEdit.participantKey !== current.participant_key ||
      handledEdit.current === requestedEdit.token ||
      !current.conditions.some(
        (condition) => condition.condition_id === requestedEdit.conditionId,
      )
    )
      return;
    handledEdit.current = requestedEdit.token;
    setCommitted(false);
    setEditor({ conditionId: requestedEdit.conditionId, revision: encounterRevision });
  }, [requestedEdit, current.participant_key, current.conditions, encounterRevision]);
  const consequences = useQuery({
    queryKey: ["condition-consequences", encounterRef, encounterRevision.toString()],
    queryFn: ({ client, signal }) =>
      readEncounterReview(client, encounterRef, encounterRevision, undefined, () =>
        getEncounterConditionConsequences(encounterRef, signal, {
          expected_revision: encounterRevision,
        }),
      ),
    retry: false,
    enabled: !!onResolveDrained,
  });
  const selected =
    editor !== null && editor !== "add"
      ? current.conditions.find((c) => c.condition_id === editor.conditionId)
      : undefined;
  const open = editor !== null;
  const [inlineRequest, setInlineRequest] = useState<UpdateConditionDraft>();
  const [inlinePreviewError, setInlinePreviewError] = useState<unknown>();
  const [valueResetEpoch, setValueResetEpoch] = useState(0);
  const cancelInlineEdit = () => {
    setInlinePreviewError(undefined);
    setInlineRequest(undefined);
    setValueResetEpoch((epoch) => epoch + 1);
    preview.reset();
  };
  const close = () => {
    preview.reset();
    setEditor(null);
  };
  const finished = () => {
    preview.reset();
    setCommitted(true);
  };
  const update = async (
    condition: EncounterParticipantConditionView,
    changes: Partial<UpdateConditionDraft>,
  ) => {
    const request = conditionUpdate(condition, encounterRevision, changes);
    setInlinePreviewError(undefined);
    let result;
    try {
      result = await onPreviewCondition(current.participant_key, request);
    } catch (error) {
      setInlinePreviewError(error);
      // The inline field returns to its saved value after a failed preview.
      return true;
    }
    if (!result.consequences.length)
      return onUpdateCondition(current.participant_key, request);
    setInlineRequest(request);
    preview.setDraft(request);
    return false;
  };
  const drainedActions = (conditionId?: number) =>
    onResolveDrained &&
    consequences.data
      ?.filter(
        (row) =>
          row.participant_key === current.participant_key &&
          row.display_condition_id === conditionId,
      )
      .map((row) => (
        <EncounterConditionConsequences
          key={row.consequence_key}
          row={row}
          encounterRef={encounterRef}
          encounterRevision={encounterRevision}
          level={current.level_override}
          disabled={disabled || consequences.isFetching || !!consequences.error}
          pending={pending}
          onResolve={onResolveDrained}
        />
      ));
  const separateLosses = drainedActions();
  const renderConditionActions = (
    condition: EncounterParticipantConditionView,
    missingPersistentSetup = false,
    recoveryAction?: ReactNode,
  ) => {
    const hpAction = drainedActions(condition.condition_id);
    const contextualAction = hpAction?.length
      ? hpAction
      : (recoveryAction ?? recoveryControls.conditionActions(condition.condition_id));
    return (
      <span className="encounter-condition-actions">
        {contextualAction && (
          <span className="encounter-condition-recovery-action">
            {contextualAction}
          </span>
        )}
        <EncounterRowAction
          tooltip="Edit"
          hideTooltip={open || missingPersistentSetup}
          className="encounter-condition-edit"
          icon={<Pencil size={14} aria-hidden="true" />}
          disabled={
            disabled ||
            !current.conditions.some(
              (entry) => entry.condition_id === condition.condition_id,
            )
          }
          aria-label={
            missingPersistentSetup
              ? `Edit setup for ${condition.name}`
              : `Edit ${condition.name}`
          }
          onClick={() => {
            cancelInlineEdit();
            setCommitted(false);
            setEditor({
              conditionId: condition.condition_id,
              revision: encounterRevision,
            });
          }}
        >
          {missingPersistentSetup ? "Edit setup" : null}
        </EncounterRowAction>
        <EncounterRowAction
          tooltip="Remove"
          tooltipPlacement="right"
          className="encounter-condition-remove"
          disabled={
            disabled ||
            !current.conditions.some(
              (entry) => entry.condition_id === condition.condition_id,
            )
          }
          aria-label={`Remove ${condition.name}`}
          icon={<X size={14} aria-hidden="true" />}
          onClick={() => {
            void onRemoveCondition(
              current.participant_key,
              condition.condition_id,
              encounterRevision,
            ).catch(() => {});
          }}
        />
      </span>
    );
  };
  const renderConditionContext = (
    condition: EncounterParticipantConditionView,
    definition = conditionDefinitions.find(
      (entry) => entry.condition_ref === condition.condition_key,
    ),
  ) => (
    <>
      {" "}
      {condition.scope.kind === "selected_participants" && (
        <span className="encounter-condition-meta">
          {definition?.scope_label}{" "}
          {condition.scope.participant_keys
            .map(
              (key) =>
                participants.find((p) => p.participant_key === key)?.display_name ??
                key,
            )
            .join(", ")}
        </span>
      )}
      {condition.source_participant_key && (
        <span className="encounter-condition-meta">
          Source:{" "}
          {participants.find(
            (p) => p.participant_key === condition.source_participant_key,
          )?.display_name ?? "Unknown participant"}
        </span>
      )}
      {condition.immunity_override && (
        <span className="encounter-condition-meta">Immunity overridden</span>
      )}
      {condition.duration && (
        <span className="encounter-condition-meta">
          {(condition.duration.unit === "rounds" && condition.duration.amount === 0) ||
          condition.duration.remaining_rounds === 0
            ? "Duration ended"
            : conditionDurationLabel(condition.duration)}
          {condition.duration.remaining_rounds !== undefined &&
          condition.duration.remaining_rounds > 0
            ? ` · ${condition.duration.remaining_rounds} rounds remaining`
            : ""}
          {condition.duration.unit === "rounds" && condition.duration.timing === null
            ? " · timing not configured"
            : ""}
        </span>
      )}
      {condition.note && (
        <span className="encounter-condition-meta" style={{ whiteSpace: "pre-wrap" }}>
          {condition.note}
        </span>
      )}
      {condition.guidance?.map((reason) => (
        <p className="encounter-condition-manual-note" key={reason}>
          {reason}
        </p>
      ))}
    </>
  );
  const renderCondition = (
    condition: EncounterParticipantConditionView,
    presentation?: {
      label: string;
      superseded: boolean;
      recovery?: ReactNode;
      immunityNote?: string;
    },
  ) => {
    const recoveryReason = presentation?.recovery
      ? ""
      : recoveryControls.conditionReason(condition.condition_id);
    const parameters = condition.parameters;
    const persistentDetail =
      parameters.kind === "persistent_damage" ||
      parameters.kind === "persistent_damage_reminder"
        ? [
            [
              parameters.formula,
              damageTypes?.find((type) => type.value === parameters.damage_type)
                ?.label ?? parameters.damage_type,
            ]
              .filter(Boolean)
              .join(" "),
            parameters.multiplier === "normal"
              ? undefined
              : parameters.multiplier === "double"
                ? "Double"
                : "Half",
          ]
            .filter(Boolean)
            .join(" · ")
        : undefined;
    const cleared = !current.conditions.some(
      (entry) => entry.condition_id === condition.condition_id,
    );
    const definition = conditionDefinitions.find(
      (d) => d.condition_ref === condition.condition_key,
    );
    const missingPersistentSetup =
      definition?.editor_kind === "persistent_damage" &&
      parameters.kind !== "persistent_damage" &&
      parameters.kind !== "persistent_damage_reminder";
    const hasValue =
      condition.value !== undefined ||
      (definition?.has_value && !definition.supports_duration_instead_of_value);
    return (
      <div
        className={[
          "encounter-condition-row encounter-condition-row--active",
          hasValue && "encounter-condition-row--valued",
          (presentation?.superseded || cleared) &&
            "encounter-condition-row--superseded",
        ]
          .filter(Boolean)
          .join(" ")}
        key={condition.condition_id.toString()}
      >
        {condition.condition_key ? (
          <Button
            type="link"
            className="encounter-condition-row__name"
            style={{ padding: 0, height: "auto", justifyContent: "start" }}
            data-atlas-condition-id={condition.condition_id.toString()}
            aria-label={presentation?.label}
            href={destinationHref(
              recordDestination({ recordKey: condition.condition_key }),
              atlasRouter,
            )}
            onClick={(event) => {
              if (!isPrimaryActivation(event)) return;
              event.preventDefault();
              onReference(condition.condition_key!, event.currentTarget);
            }}
          >
            {presentation?.label ?? condition.name}
          </Button>
        ) : (
          <span className="encounter-condition-row__name">
            {presentation?.label ?? condition.name}
          </span>
        )}
        {hasValue && (
          <Popover
            trigger="click"
            open={!open && inlineRequest?.condition_id === condition.condition_id}
            placement="bottom"
            title={condition.name}
            onOpenChange={(next) => {
              if (!next) cancelInlineEdit();
            }}
            content={
              <div className="encounter-condition-change">
                {preview.review}
                {preview.errorNotice}
                <Space>
                  <Button
                    size="small"
                    type="primary"
                    disabled={!preview.ready || disabled}
                    onClick={() => {
                      void onUpdateCondition(
                        current.participant_key,
                        preview.apply(inlineRequest!),
                      )
                        .then((ok) => {
                          if (ok) cancelInlineEdit();
                        })
                        .catch(() => {});
                    }}
                  >
                    Apply
                  </Button>
                  <AtlasTooltip title="Cancel condition change">
                    <Button
                      size="small"
                      type="text"
                      icon={<X size={14} />}
                      aria-label="Cancel condition change"
                      onClick={cancelInlineEdit}
                    />
                  </AtlasTooltip>
                </Space>
              </div>
            }
          >
            <span className="encounter-condition-row__value">
              <EncounterConditionValue
                key={valueResetEpoch}
                name={condition.name}
                value={condition.value}
                disabled={disabled || cleared}
                onCommit={(value) => update(condition, { value })}
                onClear={() =>
                  onRemoveCondition(
                    current.participant_key,
                    condition.condition_id,
                    encounterRevision,
                  )
                }
              />
            </span>
          </Popover>
        )}
        {renderConditionActions(
          condition,
          missingPersistentSetup,
          presentation?.recovery,
        )}
        {cleared && <span className="encounter-condition-meta">Cleared</span>}
        {!cleared && recoveryReason && (
          <span className="encounter-condition-meta">{recoveryReason}</span>
        )}
        {!cleared && presentation?.superseded && (
          <span className="encounter-condition-meta">Superseded</span>
        )}
        {!presentation && persistentDetail && (
          <span className="encounter-condition-meta">{persistentDetail}</span>
        )}
        {presentation?.immunityNote && (
          <p className="encounter-condition-manual-note">{presentation.immunityNote}</p>
        )}
        {renderConditionContext(condition, definition)}
      </div>
    );
  };
  const removeSelected = selected
    ? () => {
        void onRemoveCondition(
          current.participant_key,
          selected.condition_id,
          editor !== null && editor !== "add" ? editor.revision : encounterRevision,
        )
          .then(finished)
          .catch(() => {});
      }
    : undefined;
  const groupedIds = new Set(
    current.persistent_damage_groups.flatMap((group) =>
      group.sources.map((source) => source.condition_id),
    ),
  );
  const inherent = current.inherent_conditions;
  const inherentConditions = inherent?.entries ?? [];
  return (
    <section className="encounter-conditions">
      {!open && preview.errorNotice}
      {!open && !!inlinePreviewError && (
        <ErrorNotice error={inlinePreviewError} title="Could not preview condition" />
      )}
      {consequences.error && (
        <ErrorNotice
          error={consequences.error}
          compact
          title="HP changes unavailable"
          action={<Button onClick={() => void consequences.refetch()}>Retry</Button>}
        />
      )}
      {!!separateLosses?.length && (
        <div role="group" aria-label="Pending Drained HP loss">
          Drained{separateLosses}
        </div>
      )}
      <div className="encounter-conditions__header">
        <h3 className="encounter-inspector-heading">Conditions</h3>
        <AtlasTooltip title="Add Condition">
          <Button
            size="small"
            type="text"
            aria-label="Add Condition"
            icon={<Plus size={16} aria-hidden="true" />}
            disabled={disabled || addDisabled}
            onClick={(event) => {
              event.currentTarget.focus({ preventScroll: true });
              cancelInlineEdit();
              setCommitted(false);
              setAddRevision(encounterRevision);
              setEditor("add");
            }}
          />
        </AtlasTooltip>
      </div>
      {recoveryControls.notice}
      {inherent?.unavailable_reason && (
        <p className="encounter-condition-manual-note" role="status">
          {inherent.unavailable_reason}
        </p>
      )}
      {error && !open && (
        <ErrorNotice
          error={error}
          title="Condition change could not be confirmed"
          description={error}
        />
      )}
      <div className="encounter-condition-list">
        {inherentConditions.map((condition, index) => {
          const ordinal = condition.editable_rule_ordinal;
          const save =
            ordinal == null || !onAbilityState
              ? undefined
              : (value: number | null) =>
                  onAbilityState(
                    { navigation: condition.source, rule_ordinal: ordinal },
                    { kind: "set_condition_value", value },
                  );
          return (
            <div
              className={`encounter-condition-row encounter-condition-row--inherent${save ? " encounter-condition-row--valued" : ""}`}
              key={`${condition.condition_ref}:${JSON.stringify(condition.source.embedded_path)}:${ordinal == null ? `row-${index}` : `rule-${ordinal}`}`}
            >
              <Button
                type="link"
                className="encounter-condition-row__name"
                styles={{
                  root: {
                    padding: 0,
                    height: "auto",
                    justifyContent: "flex-start",
                    fontSize: "inherit",
                  },
                }}
                href={destinationHref(
                  recordDestination({ recordKey: condition.condition_ref }),
                  atlasRouter,
                )}
                onClick={(event) => {
                  if (!isPrimaryActivation(event)) return;
                  event.preventDefault();
                  onReference(condition.condition_ref, event.currentTarget);
                }}
              >
                {condition.name}
                {condition.has_value && !save ? ` ${condition.value ?? "—"}` : ""}
              </Button>
              {save && (
                <span className="encounter-condition-row__value">
                  <EncounterConditionValue
                    name={`${condition.name} from ${condition.source_name}`}
                    minimum={0}
                    value={condition.value ?? undefined}
                    disabled={disabled || pending}
                    onCommit={save}
                    onClear={() => save(null)}
                  />
                </span>
              )}
              <span className="encounter-condition-meta">
                {ordinal != null
                  ? condition.value === null
                    ? "Activation tied to "
                    : condition.value === 0
                      ? "Inactive · Source: "
                      : "Source: "
                  : condition.unavailable_reason
                    ? `${condition.unavailable_reason} · `
                    : "Inherent · "}
                <Button
                  type="link"
                  styles={{
                    root: { padding: 0, height: "auto", fontSize: "inherit" },
                  }}
                  href={destinationHref(
                    recordDestination({
                      recordKey: condition.source.record_key,
                      selection: condition.source,
                    }),
                    atlasRouter,
                  )}
                  onClick={(event) => {
                    if (!isPrimaryActivation(event)) return;
                    event.preventDefault();
                    onReference(
                      condition.source.record_key,
                      event.currentTarget,
                      condition.source,
                    );
                  }}
                >
                  {condition.source_name || condition.name}
                </Button>
              </span>
              {condition.guidance?.map((reason) => (
                <p className="encounter-condition-manual-note" key={reason}>
                  {reason}
                </p>
              ))}
            </div>
          );
        })}
        {visibleGroups.map((group) => {
          const damageType =
            damageTypes?.find((type) => type.value === group.damage_type)?.label ??
            group.damage_type;
          const recovery = onRecoverPersistent ? (
            <EncounterPersistentRecovery
              mode="explicit"
              appearance="icon"
              available={true}
              group={group}
              participantKey={current.participant_key}
              encounterRevision={encounterRevision}
              disabled={disabled}
              pending={pending}
              damageType={damageType}
              onRecover={onRecoverPersistent}
              onOpenChange={(open) =>
                setRecoveryContext(
                  open
                    ? {
                        group,
                        condition: current.conditions.find(
                          (condition) =>
                            condition.condition_id === group.selected_source_id,
                        ),
                      }
                    : null,
                )
              }
            />
          ) : undefined;
          const anchor =
            recoveryContext?.group.episode_id === group.episode_id
              ? recoveryContext.condition
              : undefined;
          const sources = [...group.sources];
          if (
            anchor &&
            !sources.some((source) => source.condition_id === anchor.condition_id)
          ) {
            const source = recoveryContext?.group.sources.find(
              (source) => source.condition_id === anchor.condition_id,
            );
            if (source) sources.push(source);
          }
          sources.sort(
            (a, b) =>
              Number(b.condition_id === group.selected_source_id) -
              Number(a.condition_id === group.selected_source_id),
          );
          const conditions = sources.flatMap((source) => {
            const condition =
              current.conditions.find(
                (entry) => entry.condition_id === source.condition_id,
              ) ?? (anchor?.condition_id === source.condition_id ? anchor : undefined);
            return condition ? [{ condition, source }] : [];
          });
          return (
            <div className="encounter-condition-group" key={group.episode_id}>
              {conditions.map(({ condition, source }) =>
                renderCondition(condition, {
                  immunityNote: group.immunity_note,
                  label: `${condition.name} · ${source.formula}${source.multiplier === "normal" ? "" : source.multiplier === "double" ? " ×2" : " ×½"} ${damageType}`,
                  recovery:
                    source.condition_id ===
                    (anchor?.condition_id ?? group.selected_source_id)
                      ? recovery
                      : undefined,
                  superseded: source.condition_id !== group.selected_source_id,
                }),
              )}
            </div>
          );
        })}
        {conditions
          .filter((condition) => !groupedIds.has(condition.condition_id))
          .map((condition) => renderCondition(condition))}
      </div>
      <ConfigProvider theme={{ token: { motion: false } }}>
        <EncounterModal
          title={selected ? `Edit ${selected.name}` : "Add condition"}
          open={open}
          destroyOnHidden
          footer={<div ref={setActionsContainer} />}
          onCancel={(event) => {
            // A keyboard drag handles its own Escape before the modal sees it.
            if (!event.defaultPrevented && !submitting && !pending) close();
          }}
          confirmLoading={submitting || pending}
          closable={!submitting && !pending}
          keyboard={!submitting && !pending}
          mask={{ closable: !submitting && !pending }}
        >
          <EncounterConditionEditor
            key={
              editor === null
                ? "closed"
                : editor === "add"
                  ? `add:${addRevision}`
                  : `${editor.conditionId}:${editor.revision}`
            }
            formId={editorFormId}
            onSubmittingChange={setSubmitting}
            actionsContainer={actionsContainer}
            condition={selected}
            participantKind={current.participant_kind}
            definitions={conditionDefinitions}
            damageTypes={damageTypes}
            standardRecoveryDc={standardRecoveryDc}
            participants={participants}
            participantKey={current.participant_key}
            disabled={disabled || (editor === "add" && addDisabled)}
            pending={pending}
            error={error}
            recovery={recovery}
            revision={
              editor !== null && editor !== "add" ? editor.revision : addRevision
            }
            onPreview={(request) =>
              onPreviewCondition(current.participant_key, request)
            }
            onReload={
              editor === "add" && addRevision !== encounterRevision
                ? () => setAddRevision(encounterRevision)
                : editor !== null &&
                    editor !== "add" &&
                    editor.revision !== encounterRevision
                  ? () => setEditor({ ...editor, revision: encounterRevision })
                  : undefined
            }
            onSave={async (request) => {
              await ("condition_id" in request
                ? onUpdateCondition(current.participant_key, request)
                : onAddCondition(request));
              finished();
            }}
            onRemove={removeSelected}
          />
        </EncounterModal>
      </ConfigProvider>
    </section>
  );
}
