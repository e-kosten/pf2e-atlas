import { normalizeTags, sameTags } from "../../shared/savedTags";
import type { FormInstance } from "antd";
import { useLayoutEffect, useRef, useState } from "react";
import type {
  EncounterSettingsView,
  EncounterSettingsMetadataView,
  UpdateEncounterRequest,
} from "../../generated/atlas";
import { savedEditConflictFields } from "../../shared/feedback/savedEditConflict";

type SavedSettings = {
  name: string;
  tags: string[];
  description: string | null;
  note: string | null;
  round_duration_seconds: number;
};

export type EncounterSettingsValues = Omit<
  SavedSettings,
  "description" | "note" | "round_duration_seconds"
> & {
  description: string;
  note: string;
  round_duration_seconds: number;
};

type Setting = keyof SavedSettings;
type Conflict = {
  fields: Setting[];
  saved?: SavedSettings;
  loading: boolean;
};

const labels = {
  name: "Name",
  tags: "Tags",
  description: "Description",
  note: "Note",
  round_duration_seconds: "Round duration",
} satisfies Record<Setting, string>;

const fields = Object.keys(labels) as Setting[];

function isSetting(field: string): field is Setting {
  return fields.some((setting) => setting === field);
}

function savedSettings(
  encounter: EncounterSettingsMetadataView,
  note: string | undefined,
): SavedSettings {
  return {
    name: encounter.name,
    tags: encounter.tags,
    description: encounter.description ?? null,
    note: note ?? null,
    round_duration_seconds: encounter.round_duration_seconds,
  };
}

function formValues(saved: SavedSettings): EncounterSettingsValues {
  return {
    ...saved,
    description: saved.description ?? "",
    note: saved.note ?? "",
    round_duration_seconds: saved.round_duration_seconds,
  };
}

function describe(value: SavedSettings[Setting]): string {
  if (Array.isArray(value)) return value.join(", ") || "None";
  return value == null || value === "" ? "Empty" : String(value);
}

function copySetting<K extends Setting>(
  target: SavedSettings,
  source: SavedSettings,
  field: K,
) {
  target[field] = source[field];
}

export function useEncounterSettingsDraft({
  encounter,
  encounterNote,
  form,
  onSave,
  onRefreshConflict,
  onConflictChange,
}: {
  encounter: EncounterSettingsMetadataView;
  encounterNote: string | undefined;
  form: FormInstance<EncounterSettingsValues>;
  onSave: (request: UpdateEncounterRequest) => Promise<unknown>;
  onRefreshConflict: () => Promise<EncounterSettingsView | undefined>;
  onConflictChange?: (blocked: boolean) => void;
}) {
  const baseline = useRef(savedSettings(encounter, encounterNote));
  const [conflict, setConflict] = useState<Conflict>();

  useLayoutEffect(() => {
    const saved = savedSettings(encounter, encounterNote);
    const values = formValues(saved);
    // Advance the expected value only when the corresponding input is updated.
    const untouched = fields.filter((field) => !form.isFieldTouched(field));
    for (const field of untouched) {
      copySetting(baseline.current, saved, field);
    }
    form.setFields(
      untouched.map((name) => ({ name, value: values[name], touched: false })),
    );
  }, [encounter, encounterNote, form]);

  async function loadConflict(conflictingFields: Setting[]) {
    setConflict({ fields: conflictingFields, loading: true });
    onConflictChange?.(true);
    const view = await onRefreshConflict();
    setConflict({
      fields: conflictingFields,
      saved:
        view?.encounter.encounter_key === encounter.encounter_key
          ? savedSettings(view.encounter, view.note)
          : undefined,
      loading: false,
    });
  }

  function changed(
    field: Setting,
    original: EncounterSettingsValues,
    current: EncounterSettingsValues,
  ) {
    if (!form.isFieldTouched(field)) return false;
    return field === "tags"
      ? !sameTags(current.tags, original.tags)
      : original[field] !== current[field];
  }

  async function submit(values: EncounterSettingsValues) {
    if (conflict) return;
    const expected = baseline.current;
    const original = formValues(expected);
    function edit<K extends Setting>(
      field: K,
      encode: (value: EncounterSettingsValues[K]) => SavedSettings[K],
    ) {
      if (!changed(field, original, values)) {
        return undefined;
      }
      return { expected: expected[field], value: encode(values[field]) };
    }

    const name = edit("name", (value) => value);
    const tags = edit("tags", normalizeTags);
    const description = edit("description", (value) => value || null);
    const note = edit("note", (value) => value || null);
    const roundDuration = edit("round_duration_seconds", (value) => value);
    try {
      await onSave({
        ...(name && { name }),
        ...(tags && { tags }),
        ...(description && { description }),
        ...(note && { note }),
        ...(roundDuration && { round_duration_seconds: roundDuration }),
      });
      form.setFields(fields.map((field) => ({ name: field, touched: false })));
    } catch (error) {
      const conflictingFields = savedEditConflictFields(error)?.filter(isSetting);
      if (conflictingFields?.length) await loadConflict(conflictingFields);
      // Other failures belong to the encounter mutation owner.
    }
  }

  function resolve(field: Setting, saved: SavedSettings, useSaved: boolean) {
    copySetting(baseline.current, saved, field);
    if (useSaved) {
      form.setFields([
        {
          name: field,
          value: formValues(saved)[field],
          touched: false,
          errors: [],
        },
      ]);
    }
    form.scrollToField(field, {
      focus: true,
      block: "nearest",
      scrollMode: "if-needed",
    });
    const remaining = conflict?.fields.filter((candidate) => candidate !== field);
    if (remaining?.length && conflict) {
      setConflict({ ...conflict, fields: remaining });
    } else {
      setConflict(undefined);
      onConflictChange?.(false);
    }
  }

  function reviewFields() {
    const saved = conflict?.saved;
    if (!saved || !conflict) return [];
    return conflict.fields.map((field) => ({
      field,
      label: labels[field],
      saved: describe(saved[field]),
      draft: describe(form.getFieldValue(field)),
      onUseSaved: () => resolve(field, saved, true),
      onKeepMine: () => resolve(field, saved, false),
    }));
  }

  return {
    submit,
    savedName: () => baseline.current.name,
    hasChanges: () => {
      const original = formValues(baseline.current);
      const current = form.getFieldsValue();
      return fields.some((field) => changed(field, original, current));
    },
    conflict,
    reviewFields,
    retryConflict: () => {
      if (conflict && !conflict.loading) void loadConflict(conflict.fields);
    },
  };
}
