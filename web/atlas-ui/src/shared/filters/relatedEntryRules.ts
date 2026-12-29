import type { RuleGroupType } from "react-querybuilder";
import type {
  FilterEditorFieldView,
  QueryRelationshipDirection,
} from "../../generated/atlas";
import {
  BOOLEAN_CONDITION,
  RELATED_CONDITION,
  builderPredicate,
  emptyGroup,
  isBuilderGroup,
  isClearedOperand,
  requiresMemberCondition,
  type PredicateRule,
} from "./queryBuilder";

export function isEmbeddedEntryField(
  field: FilterEditorFieldView | undefined,
): boolean {
  return (
    field?.definition.field_type === "collection" &&
    field.definition.scope === null &&
    field.definition.path.startsWith("embedded.")
  );
}

export function presenceOnly(group: RuleGroupType): boolean {
  const [rule] = group.rules;
  return (
    !rule ||
    (group.rules.length === 1 &&
      !group.not &&
      !("rules" in rule) &&
      rule.field === BOOLEAN_CONDITION &&
      rule.operator === "constant" &&
      !(rule as PredicateRule).meta?.atlasExcluded &&
      rule.value === true)
  );
}

export type RelatedEntryDraft = {
  relation: "contains" | QueryRelationshipDirection;
  collection: string | undefined;
  query: RuleGroupType;
  includeContents: boolean;
  excluded: boolean;
};

export function relatedEntryDraft(
  rule: PredicateRule,
  collection: FilterEditorFieldView | undefined,
): RelatedEntryDraft {
  const applied = collection ? rule.value : rule.value?.query;
  const query = isBuilderGroup(applied) ? applied : emptyGroup();
  return {
    relation:
      collection || !isBuilderGroup(applied)
        ? "contains"
        : rule.operator === "outgoing"
          ? "outgoing"
          : "incoming",
    collection: collection?.definition.id,
    query: collection && presenceOnly(query) ? emptyGroup() : query,
    includeContents: rule.value?.includeContents ?? true,
    excluded: rule.meta?.atlasExcluded ?? false,
  };
}

/** A partial member must not drop out of a related match alongside a complete sibling. */
function complete(
  group: RuleGroupType,
  fields: FilterEditorFieldView[],
  scope: string | null,
): boolean {
  return (
    group.rules.length > 0 &&
    group.rules.every((rule) => {
      if ("rules" in rule) return complete(rule, fields, scope);
      const field = fields.find(
        ({ definition }) => definition.id === rule.field && definition.scope === scope,
      )?.definition;
      if (!field) return rule.field === BOOLEAN_CONDITION;
      if (rule.operator === "exists" && requiresMemberCondition(field.path))
        return isBuilderGroup(rule.value) && complete(rule.value, fields, field.path);
      return !isClearedOperand(rule, field);
    })
  );
}

export function relatedEntryReplacement(
  rule: PredicateRule,
  draft: RelatedEntryDraft,
  fields: FilterEditorFieldView[],
  scope: string | null,
): PredicateRule | undefined {
  const { query, relation } = draft;
  if (relation !== "contains" || query.rules.length) {
    if (!complete(query, fields, scope)) return;
    try {
      if (
        !builderPredicate(
          query,
          fields.map(({ definition }) => definition),
          scope,
        )
      )
        return;
    } catch {
      // The shared condition controls present the field-specific validation.
      return;
    }
  }
  const base = { ...rule, meta: { ...rule.meta, atlasExcluded: draft.excluded } };
  if (relation === "contains") {
    if (!draft.collection) return;
    return { ...base, field: draft.collection, operator: "exists", value: query };
  }
  return {
    ...base,
    field: RELATED_CONDITION,
    operator: relation,
    value: { query, includeContents: draft.includeContents },
  };
}
