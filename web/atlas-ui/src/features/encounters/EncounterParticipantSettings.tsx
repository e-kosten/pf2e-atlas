import { literalInputProps } from "../../shared/ui/forms/literalInputProps";
import { MarkdownEditor } from "../../shared/documents/MarkdownEditor";
import { userErrorMessage } from "../../shared/feedback/errorMessages";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { EncounterModal } from "./EncounterModal";
import {
  Button,
  Checkbox,
  Dropdown,
  Form,
  Input,
  InputNumber,
  Select,
  Segmented,
  Space,
} from "antd";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import type {
  EncounterParticipantView,
  UpdateEncounterParticipantEdit,
} from "../../generated/atlas";
import { Settings } from "lucide-react";
import { optionalIntegerInput } from "./participantEdits";

type ParticipantValues = {
  name: string;
  initiative: string;
  side: EncounterParticipantView["side"];
  adjustment?: EncounterParticipantView["participant_variant"];
  note: string;
};

export function EncounterParticipantSettings({
  participant,
  disabled,
  pending,
  error,
  recovery,
  onUpdate,
  onLifeSettings,
  onReset,
}: {
  participant: EncounterParticipantView;
  onReset?: () => void;
  disabled: boolean;
  pending: boolean;
  error?: string;
  recovery?: ReactNode;
  onUpdate: (
    participantKey: string,
    request: UpdateEncounterParticipantEdit,
  ) => Promise<boolean>;
  onLifeSettings?: (
    settings: Omit<
      import("../../generated/atlas").SetEncounterLifeSettingsRequest,
      "request_id" | "expected_encounter_revision"
    >,
  ) => Promise<boolean>;
}) {
  const formId = useId();
  const settingsTrigger = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [committed, setCommitted] = useState(false);
  const [savingLifeSettings, setSavingLifeSettings] = useState(false);
  const adjustmentUnknown =
    participant.participant_kind === "creature" &&
    participant.status === "active" &&
    participant.variant_origin === "inherited_unknown";
  const openSettings = () => {
    settingsTrigger.current?.focus({ preventScroll: true });
    setCommitted(false);
    setOpen(true);
  };
  return (
    <>
      <Dropdown
        trigger={["click"]}
        menu={{
          items: [
            { key: "edit", label: "Edit participant" },
            ...(onReset
              ? [
                  { type: "divider" as const },
                  { key: "reset", label: "Reset to baseline" },
                ]
              : []),
          ],
          onClick: ({ key }) => {
            if (key === "reset") {
              settingsTrigger.current?.focus({ preventScroll: true });
              onReset?.();
            } else openSettings();
          },
        }}
      >
        <Button
          type="text"
          ref={settingsTrigger}
          aria-label="Participant settings"
          icon={<Settings size={16} aria-hidden="true" />}
          disabled={disabled}
        />
      </Dropdown>
      {adjustmentUnknown && (
        <Button type="link" size="small" onClick={openSettings} disabled={disabled}>
          Choose an adjustment
        </Button>
      )}
      <EncounterModal
        title="Participant settings"
        open={open && !(committed && !disabled)}
        destroyOnHidden
        footer={
          <Space>
            <Button disabled={pending} onClick={() => setOpen(false)}>
              Cancel
            </Button>
            <Button
              type="primary"
              htmlType="submit"
              form={formId}
              loading={pending && !savingLifeSettings}
              disabled={disabled}
            >
              Save
            </Button>
          </Space>
        }
        onCancel={() => setOpen(false)}
        closable={!pending}
        keyboard={!pending}
        mask={{ closable: !pending }}
      >
        <ParticipantSettingsForm
          formId={formId}
          participant={participant}
          adjustmentUnknown={adjustmentUnknown}
          disabled={disabled && !savingLifeSettings}
          pending={pending && !savingLifeSettings}
          error={error}
          recovery={recovery}
          lifeSettings={
            participant.participant_kind !== "hazard" && onLifeSettings ? (
              <LifeSettings
                participant={participant}
                disabled={disabled || pending}
                onSave={async (settings) => {
                  setSavingLifeSettings(true);
                  try {
                    return await onLifeSettings(settings);
                  } finally {
                    setSavingLifeSettings(false);
                  }
                }}
              />
            ) : undefined
          }
          onSave={async (request) => {
            if (disabled || pending) return;
            const refreshed = await onUpdate(participant.participant_key, request);
            if (refreshed) setOpen(false);
            else setCommitted(true);
          }}
        />
      </EncounterModal>
    </>
  );
}

function ParticipantSettingsForm({
  participant,
  adjustmentUnknown,
  disabled,
  pending,
  error,
  recovery,
  lifeSettings,
  formId,
  onSave,
}: {
  participant: EncounterParticipantView;
  adjustmentUnknown: boolean;
  disabled: boolean;
  pending: boolean;
  error?: string;
  recovery?: ReactNode;
  lifeSettings?: ReactNode;
  formId: string;
  onSave: (request: UpdateEncounterParticipantEdit) => Promise<void>;
}) {
  const name = useId();
  const [form] = Form.useForm<ParticipantValues>();
  useEffect(() => {
    const values: ParticipantValues = {
      name: participant.display_name,
      initiative: participant.initiative?.toString() ?? "",
      side: participant.side,
      adjustment: adjustmentUnknown ? undefined : participant.participant_variant,
      note: participant.note ?? "",
    };
    for (const field of Object.keys(values) as Array<keyof ParticipantValues>) {
      if (!form.isFieldTouched(field))
        form.setFields([{ name: field, value: values[field], touched: false }]);
    }
  }, [adjustmentUnknown, form, participant]);
  return (
    <>
      {recovery}
      {error && (
        <ErrorNotice
          error={error}
          title="Participant changes could not be confirmed"
          description={error}
        />
      )}
      <Form
        name={name}
        id={formId}
        form={form}
        layout="vertical"
        disabled={disabled || pending}
        onFinish={async (values) => {
          if (disabled) return;
          const initiative = optionalIntegerInput(values.initiative ?? "");
          if (initiative === null) return;
          try {
            await onSave({
              expected_revision: participant.revision,
              ...(form.isFieldTouched("name") && { display_name: values.name }),
              ...(form.isFieldTouched("initiative") && {
                initiative: initiative ?? null,
              }),
              ...(form.isFieldTouched("side") && { side: values.side }),
              ...(form.isFieldTouched("adjustment") &&
                values.adjustment && {
                  participant_variant: values.adjustment,
                }),
              ...(form.isFieldTouched("note") && { note: values.note || null }),
            });
          } catch {
            /* The mutation owner displays the error; retain the draft. */
          }
        }}
      >
        <Form.Item
          name="name"
          label="Name"
          rules={[
            { required: true, whitespace: true, message: "Enter a participant name." },
          ]}
        >
          <Input {...literalInputProps} aria-label="Participant name" />
        </Form.Item>
        <Form.Item
          name="initiative"
          label="Initiative"
          rules={[
            {
              validator: (_rule, value: string | undefined) =>
                optionalIntegerInput(value ?? "") === null
                  ? Promise.reject(new Error("Enter a whole number or leave blank."))
                  : Promise.resolve(),
            },
          ]}
        >
          <Input
            {...literalInputProps}
            aria-label="Participant initiative"
            inputMode="numeric"
          />
        </Form.Item>
        <Form.Item name="side" label="Side" rules={[{ required: true }]}>
          <Select
            aria-label="Participant side"
            options={[
              { value: "pc", label: "Player Characters" },
              { value: "ally", label: "Ally" },
              { value: "enemy", label: "Enemy" },
              { value: "neutral", label: "Neutral" },
              { value: "hazard", label: "Hazard" },
            ]}
          />
        </Form.Item>
        {participant.participant_kind === "creature" && (
          <Form.Item name="adjustment" label="Adjustment">
            <Select
              aria-label="Adjustment"
              placeholder="Choose an adjustment"
              options={[
                { value: "normal", label: "Normal" },
                { value: "elite", label: "Elite" },
                { value: "weak", label: "Weak" },
              ]}
            />
          </Form.Item>
        )}
        <Form.Item name="note" label="Notes">
          <MarkdownEditor label="Participant notes" />
        </Form.Item>
        {lifeSettings}
      </Form>
    </>
  );
}

function LifeSettings({
  participant,
  disabled,
  onSave,
}: {
  participant: EncounterParticipantView;
  disabled: boolean;
  onSave: NonNullable<
    Parameters<typeof EncounterParticipantSettings>[0]["onLifeSettings"]
  >;
}) {
  const [threshold, setThreshold] = useState<number | null>(
    participant.base_death_threshold,
  );
  const [error, setError] = useState<string>();
  const [pendingMortality, setPendingMortality] =
    useState<EncounterParticipantView["mortality"]>();
  const save = async (settings: Parameters<typeof onSave>[0]) => {
    setError(undefined);
    try {
      await onSave(settings);
    } catch (cause) {
      setError(userErrorMessage(cause, "Could not save settings."));
    }
  };
  return (
    <section className="encounter-life-settings" aria-label="Dying settings">
      {error && <ErrorNotice error={error} title={error} />}
      <Checkbox
        checked={participant.track_dying}
        disabled={disabled}
        onChange={(e) => void save({ track_dying: e.target.checked })}
      >
        Track dying
      </Checkbox>
      {participant.track_dying && (
        <div className="encounter-life-settings__fields">
          <Form.Item label="Death threshold" style={{ marginBottom: 0 }}>
            <InputNumber
              {...literalInputProps}
              style={{ width: "100%" }}
              aria-label="Death threshold"
              disabled={disabled}
              min={1}
              precision={0}
              value={threshold}
              onChange={setThreshold}
              onBlur={() => {
                if (
                  threshold != null &&
                  threshold > 0 &&
                  Number.isSafeInteger(threshold) &&
                  threshold !== participant.base_death_threshold
                )
                  void save({
                    track_dying: true,
                    base_death_threshold: threshold,
                  });
              }}
            />
          </Form.Item>
        </div>
      )}
      <Segmented<EncounterParticipantView["mortality"]>
        className="encounter-life-settings__status"
        aria-label="Life status"
        disabled={disabled}
        value={pendingMortality ?? participant.mortality}
        options={[
          { value: "alive", label: "Alive" },
          { value: "dead", label: "Dead" },
        ]}
        onChange={async (mortality) => {
          setPendingMortality(mortality);
          try {
            await save({ track_dying: participant.track_dying, mortality });
          } finally {
            setPendingMortality(undefined);
          }
        }}
      />
    </section>
  );
}
