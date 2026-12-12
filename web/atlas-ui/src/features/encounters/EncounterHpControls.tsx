import { AtlasTooltip } from "../../shared/ui/AtlasTooltip";
import { HitPointMeter } from "../../shared/ui/HitPointMeter";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { EncounterHpValue } from "./EncounterHpValue";
import { NumberFact } from "../../shared/records/presentationFacts";
import { EncounterModal } from "./EncounterModal";
import { Button } from "antd";
import { Pencil } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type {
  EncounterParticipantView,
  EncounterHpAction,
} from "../../generated/atlas";
import { EncounterHpAmount } from "./EncounterHpAmount";
import { EncounterHpEditor } from "./EncounterHpEditor";

export function EncounterHpControls({
  current,
  disabled = false,
  pending = false,
  error,
  recovery,
  onAction,
  statusControl,
}: {
  current: EncounterParticipantView;
  disabled?: boolean;
  pending?: boolean;
  error?: string;
  recovery?: ReactNode;
  onAction: (action: EncounterHpAction) => Promise<boolean>;
  statusControl?: ReactNode;
}) {
  const [editorOpen, setEditorOpen] = useState(false);
  const [committed, setCommitted] = useState(false);
  const addTemporaryButton = useRef<HTMLButtonElement>(null);
  const [temporaryFocusRequest, setTemporaryFocusRequest] = useState<{
    participantKey: string;
    revision: number;
  }>();
  const restoredTemporaryFocus = useRef<typeof temporaryFocusRequest>(undefined);
  useLayoutEffect(() => {
    if (
      !temporaryFocusRequest ||
      restoredTemporaryFocus.current === temporaryFocusRequest ||
      disabled
    )
      return;
    const sameParticipant =
      temporaryFocusRequest.participantKey === current.participant_key;
    if (sameParticipant && temporaryFocusRequest.revision === current.revision) return;
    restoredTemporaryFocus.current = temporaryFocusRequest;
    if (sameParticipant && document.activeElement === document.body)
      addTemporaryButton.current?.focus({ preventScroll: true });
  }, [current.participant_key, current.revision, disabled, temporaryFocusRequest]);
  const hpKnown = current.current_hp !== undefined;
  const maxKnown = current.effective_max_hp.state === "value";

  return (
    <div className="encounter-hp-panel">
      <div className="encounter-hp-panel__header">
        <div className="encounter-hp-panel__identity">
          <h3 className="encounter-inspector-heading">HP</h3>
          <span className="encounter-hp-panel__values" aria-label="HP summary">
            <EncounterHpValue
              label="Current HP"
              value={current.current_hp}
              disabled={disabled}
              onCommit={(input) =>
                onAction({ kind: "set_current", input: input || null })
              }
            />
            <span>/</span>
            <span className="encounter-hp-maximum">
              <NumberFact fact={current.effective_max_hp} label="Maximum HP" />
            </span>
            {current.temporary_hp > 0 && (
              <>
                <span>+</span>
                <EncounterHpValue
                  label="Temporary HP"
                  value={current.temporary_hp}
                  disabled={disabled}
                  onCommit={(input) => onAction({ kind: "set_temporary", input })}
                  onRestoreFocus={() =>
                    setTemporaryFocusRequest({
                      participantKey: current.participant_key,
                      revision: current.revision,
                    })
                  }
                />
                <span>temp</span>
              </>
            )}
          </span>
          {current.temporary_hp === 0 && (
            <EncounterHpValue
              label="Temporary HP"
              value={0}
              addLabel="Add temp HP"
              buttonRef={addTemporaryButton}
              disabled={disabled}
              onCommit={(input) => onAction({ kind: "set_temporary", input })}
            />
          )}
        </div>
        <div className="encounter-hp-panel__actions">
          {statusControl}
          <AtlasTooltip title="Edit HP">
            <Button
              size="small"
              type="text"
              aria-label="Edit HP"
              icon={<Pencil size={14} />}
              disabled={disabled}
              onClick={() => {
                setCommitted(false);
                setEditorOpen(true);
              }}
            />
          </AtlasTooltip>
        </div>
      </div>
      <HitPointMeter
        current={current.current_hp}
        maximum={maxKnown ? (current.effective_max_hp.value ?? undefined) : undefined}
        temporary={current.temporary_hp}
      />
      {error && !editorOpen && (
        <ErrorNotice
          error={error}
          title="HP update could not be confirmed"
          description={error}
        />
      )}
      <EncounterHpAmount
        healUnavailableReason={
          current.max_hp !== undefined && !maxKnown
            ? (current.effective_max_hp.adjustment?.notes[0]?.reason ??
              "Maximum HP is unavailable.")
            : undefined
        }
        key={current.participant_key}
        disabled={disabled || !hpKnown}
        pending={pending && hpKnown}
        onAction={async (action) => {
          // A resolved write is committed even when its follow-up read failed.
          // Clear the amount so read recovery cannot repeat saved damage/healing.
          await onAction(action);
          return true;
        }}
      />
      <EncounterModal
        title="Edit HP"
        open={editorOpen && !(committed && !disabled)}
        destroyOnHidden
        footer={null}
        onCancel={() => setEditorOpen(false)}
        closable={!pending}
        keyboard={!pending}
        mask={{ closable: !pending }}
      >
        <EncounterHpEditor
          current={current}
          disabled={disabled}
          pending={pending}
          error={error}
          recovery={recovery}
          onAction={onAction}
          onCancel={() => setEditorOpen(false)}
          onCommitted={(refreshed) => {
            if (refreshed) setEditorOpen(false);
            else setCommitted(true);
          }}
        />
      </EncounterModal>
    </div>
  );
}
