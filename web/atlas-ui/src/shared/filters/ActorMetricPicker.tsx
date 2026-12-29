import { searchableSelectProps } from "../ui/pickers/searchableSelectProps";
import { Select } from "antd";
import type { FilterEditorFieldView, FilterMetricKind } from "../../generated/atlas";

/** Entity/statistic selection changes only the rule's concrete catalog field. */
export function ActorMetricPicker({
  kind,
  fields,
  value,
  disabled,
  onChange,
}: {
  kind: FilterMetricKind;
  fields: FilterEditorFieldView[];
  value: string;
  disabled?: boolean;
  onChange: (field: string) => void;
}) {
  const current = fields.find((field) => field.definition.id === value)?.actor_metric;
  const candidates = fields.flatMap((field) => {
    const metric = field.actor_metric;
    return metric?.kind === kind ? [{ field, metric }] : [];
  });
  const entities = new Map(
    candidates.map(({ metric }) => [metric.entity, metric.entity_label]),
  );
  const measure =
    current?.measure ??
    (candidates.some(({ metric }) => metric.measure === "modifier")
      ? "modifier"
      : "rank");
  return (
    <>
      <Select
        {...searchableSelectProps}
        virtual={false}
        aria-label={kind === "ability" ? "Ability" : "Skill"}
        placeholder={kind === "ability" ? "Choose an ability…" : "Choose a skill…"}
        showSearch={{ optionFilterProp: "label" }}
        disabled={disabled}
        value={current?.entity}
        options={[...entities].map(([value, label]) => ({ value, label }))}
        onChange={(entity) => {
          const candidate =
            candidates.find(
              ({ metric }) => metric.entity === entity && metric.measure === measure,
            ) ?? candidates.find(({ metric }) => metric.entity === entity);
          if (candidate) onChange(candidate.field.definition.id);
        }}
      />
      {kind === "skill" && current && (
        <Select
          virtual={false}
          aria-label="Skill statistic"
          disabled={disabled}
          value={measure}
          options={candidates
            .filter(({ metric }) => metric.entity === current.entity)
            .map(({ metric }) => ({
              value: metric.measure,
              label: metric.measure === "modifier" ? "Modifier" : "Proficiency rank",
            }))}
          onChange={(next) => {
            const candidate = candidates.find(
              ({ metric }) =>
                metric.entity === current.entity && metric.measure === next,
            );
            if (candidate) onChange(candidate.field.definition.id);
          }}
        />
      )}
    </>
  );
}
