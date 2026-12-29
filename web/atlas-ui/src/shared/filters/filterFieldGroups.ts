import type { FilterEditorView, FilterMetricKind } from "../../generated/atlas";
import {
  BOOLEAN_CONDITION,
  LINK_CONDITION,
  PROGRESSION_FROM_CONDITION,
  RELATED_CONDITION,
} from "./queryBuilder";
import { isEmbeddedEntryField } from "./relatedEntryRules";
import { ACTOR_METRIC_CHOOSERS, actorMetricKind } from "./actorMetricFields";

export type FieldMenuContext = {
  editor: FilterEditorView;
  scope: string | null;
  narrowFields: boolean;
  relatedTarget: boolean;
  allowRecordLinks: boolean;
  allowProgressionFrom: boolean;
};

type FilterFieldOption = {
  value: string;
  label: string;
  searchText: string;
  rowLabel?: string;
};
export function filterFieldGroups(
  {
    editor,
    scope,
    narrowFields,
    relatedTarget,
    allowRecordLinks,
    allowProgressionFrom,
  }: FieldMenuContext,
  addingCondition: boolean,
  currentField?: string,
  excluded?: ReadonlySet<string>,
): {
  label: string;
  options: FilterFieldOption[];
}[] {
  const currentMetric =
    scope === null &&
    currentField &&
    actorMetricKind(
      currentField,
      editor.groups
        .flatMap((group) => group.fields)
        .find(
          (field) =>
            field.definition.scope === scope && field.definition.id === currentField,
        ),
    );
  const seenKinds = new Set<FilterMetricKind>();
  return [
    ...editor.groups
      .map((group) => ({
        label: group.label,
        options: group.fields
          .filter(
            (field) =>
              field.definition.scope === scope &&
              !isEmbeddedEntryField(field) &&
              (scope !== null ||
                field.definition.id === currentField ||
                !field.existing_only) &&
              (field.definition.id === currentField ||
                !relatedTarget ||
                scope === null ||
                field.definition.path !== "kind" ||
                field.definition.choices.length !== 1) &&
              (scope === null || field.definition.field_type !== "collection") &&
              (addingCondition
                ? !narrowFields || field.applicable
                : !excluded?.has(field.definition.id) ||
                  field.definition.id === currentField ||
                  field.unit_fields.some((unit) => unit.field_id === currentField) ||
                  (currentMetric && field.actor_metric?.kind === currentMetric)) &&
              (!field.unit_fields.length ||
                field.unit_fields[0].field_id === field.definition.id),
          )
          .flatMap<FilterFieldOption>((field) => {
            const kind = scope === null ? field.actor_metric?.kind : null;
            if (kind) {
              if (seenKinds.has(kind)) return [];
              seenKinds.add(kind);
              const label = kind === "ability" ? "Ability" : "Skill";
              return [
                {
                  value: ACTOR_METRIC_CHOOSERS[kind],
                  label,
                  searchText:
                    label +
                    " " +
                    group.fields
                      .filter((candidate) => candidate.actor_metric?.kind === kind)
                      .map((candidate) => candidate.label)
                      .join(" "),
                },
              ];
            }
            return [
              {
                value: field.definition.id,
                label: field.contextual_label?.menu ?? field.label,
                rowLabel: field.contextual_label?.row ?? field.label,
                searchText: field.label,
              },
            ];
          }),
      }))
      .filter((group) => group.options.length),
    ...(scope === null && !relatedTarget
      ? [
          {
            label: "Relationships",
            options: [
              {
                value: RELATED_CONDITION,
                label: "Related entries",
                searchText:
                  "Related entries contains abilities spells equipment links to linked from",
              },
              ...(allowRecordLinks || currentField === LINK_CONDITION
                ? [
                    {
                      value: LINK_CONDITION,
                      label: "Record links",
                      searchText: "Record links",
                    },
                  ]
                : []),
              ...(allowProgressionFrom || currentField === PROGRESSION_FROM_CONDITION
                ? [
                    {
                      value: PROGRESSION_FROM_CONDITION,
                      label: "Progression from",
                      searchText:
                        "Progression from prerequisite offers automatic grants conditional grants contributed by contributor required dedications direct indirect dependents descendants",
                    },
                  ]
                : []),
            ],
          },
        ]
      : []),
    ...(currentField === BOOLEAN_CONDITION
      ? [
          {
            label: "Technical condition",
            options: [
              {
                value: BOOLEAN_CONDITION,
                label: "Constant condition",
                searchText: "Constant condition",
              },
            ],
          },
        ]
      : []),
  ];
}
