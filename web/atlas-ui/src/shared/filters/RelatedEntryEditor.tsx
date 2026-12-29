import { searchableSelectProps } from "../ui/pickers/searchableSelectProps";
import { Button, Checkbox, Select, Typography, type SelectProps } from "antd";
import { useId, useRef, useState, type ReactNode } from "react";
import type { RuleGroupType } from "react-querybuilder";
import type {
  FilterEditorFieldView,
  QueryRelationshipDirection,
} from "../../generated/atlas";
import { AtlasModal } from "../ui/overlays/AtlasModal";
import {
  isEmbeddedEntryField,
  presenceOnly,
  relatedEntryDraft,
  relatedEntryReplacement,
  type RelatedEntryDraft as Draft,
} from "./relatedEntryRules";
import { filterValueLabel } from "./filterValueLabel";
import {
  emptyGroup,
  isClearedOperand,
  isBuilderGroup,
  type PredicateRule,
} from "./queryBuilder";

function linkVerb(direction: QueryRelationshipDirection, excluded = false) {
  if (direction === "outgoing") return excluded ? "Not linked from" : "Linked from";
  return excluded ? "Does not link to" : "Links to";
}

function simpleSummary(
  query: RuleGroupType,
  fields: FilterEditorFieldView[],
  scope: string | null,
) {
  if (
    query.not ||
    query.combinator !== "and" ||
    !query.rules.length ||
    query.rules.length > 2
  )
    return "Matching filters";
  const labels = [];
  for (const rule of query.rules) {
    if ("rules" in rule || (rule as PredicateRule).meta?.atlasExcluded)
      return "Matching filters";
    const field = fields.find(
      (field) => field.definition.id === rule.field && field.definition.scope === scope,
    );
    const operator = field?.operators.find(
      (option) => option.operator === rule.operator,
    );
    const value = rule.value;
    if (
      !field ||
      !operator ||
      isClearedOperand(rule, field.definition) ||
      (typeof value !== "string" && typeof value !== "number") ||
      operator.operand !== "scalar"
    )
      return "Matching filters";
    const label = filterValueLabel(field, String(value));
    if (label.length > 40) return "Matching filters";
    labels.push([field.label, operator.label, label].join(" "));
  }
  return labels.join(" · ");
}

export function RelatedEntrySummary({
  rule,
  fields,
}: {
  rule: PredicateRule;
  fields: FilterEditorFieldView[];
}) {
  const collection = fields.find(
    (field) => field.definition.id === rule.field && isEmbeddedEntryField(field),
  );
  const query = collection ? rule.value : rule.value?.query;
  if (!isBuilderGroup(query)) return null;
  const excluded = rule.meta?.atlasExcluded ?? false;
  return (
    <Typography.Text type="secondary" className="filter-link-summary">
      {collection
        ? (excluded ? "Does not contain" : "Contains") + " · " + collection.label
        : linkVerb(rule.operator === "outgoing" ? "outgoing" : "incoming", excluded)}
      {" · "}
      {collection && presenceOnly(query)
        ? "Any entry"
        : simpleSummary(query, fields, collection?.definition.path ?? null)}
      {!collection && rule.value?.includeContents === false && " · Main entry only"}
    </Typography.Text>
  );
}

function RelatedEntrySelect<Value extends string>({
  label,
  ...props
}: SelectProps<Value> & { label: string }) {
  const id = useId();
  return (
    <div className="related-entry-editor__field">
      <label htmlFor={id}>{label}</label>
      <Select
        {...props}
        id={id}
        styles={{
          root: { width: "100%" },
          popup: { listItem: { whiteSpace: "normal", overflowWrap: "anywhere" } },
        }}
      />
    </div>
  );
}

function filterDescription(draft: Draft, scope: string | null) {
  if (draft.relation === "incoming")
    return "Find entries that link to an entry matching this filter group.";
  if (draft.relation === "outgoing")
    return "Find entries linked from an entry matching this filter group.";
  if (!draft.query.rules.length)
    return "Matches any entry of the selected type. Add conditions to narrow the match.";
  return scope === "embedded.spells"
    ? "Find entries with a spell that matches this filter group."
    : "Find entries with a contained entry that matches this filter group.";
}

export function RelatedEntryEditor({
  rule,
  fields,
  disabled,
  linkLimitReached,
  onApply,
  renderConditions,
}: {
  rule: PredicateRule;
  fields: FilterEditorFieldView[];
  disabled?: boolean;
  linkLimitReached: boolean;
  onApply: (rule: PredicateRule) => void;
  renderConditions: (
    query: RuleGroupType,
    change: (query: RuleGroupType) => void,
    scope: string | null,
  ) => ReactNode;
}) {
  const collections = fields.filter(isEmbeddedEntryField);
  const applied = collections.find((field) => field.definition.id === rule.field);
  const appliedQuery = applied ? rule.value : rule.value?.query;
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState<Draft>();
  const opener = useRef<HTMLButtonElement>(null);
  const configured = !!applied || isBuilderGroup(appliedQuery);
  function begin() {
    setDraft(relatedEntryDraft(rule, applied));
    setOpen(true);
  }
  const collection = collections.find(
    (field) => field.definition.id === draft?.collection,
  );
  const scope = draft?.relation === "contains" ? collection?.definition.path : null;
  const exceedsLinkLimit = draft && draft.relation !== "contains" && linkLimitReached;
  const replacement =
    draft && scope !== undefined && !exceedsLinkLimit
      ? relatedEntryReplacement(rule, draft, fields, scope)
      : undefined;
  function apply() {
    if (!replacement) return;
    onApply(replacement);
    setOpen(false);
  }

  return (
    <div className="filter-rule-value">
      <Button
        className="filter-related-action"
        ref={opener}
        disabled={disabled}
        onClick={begin}
      >
        {configured ? "Edit related entries" : "Configure related entries"}
      </Button>
      <AtlasModal
        title="Related entries"
        width={640}
        open={open}
        onCancel={() => setOpen(false)}
        onOk={apply}
        okText="Apply"
        okButtonProps={{ disabled: !replacement }}
        afterClose={() => opener.current?.focus({ preventScroll: true })}
        destroyOnHidden
      >
        {draft && (
          <div className="related-entry-editor">
            <div className="related-entry-editor__choices">
              <RelatedEntrySelect
                label="Relationship"
                value={draft.relation}
                options={[
                  { value: "contains", label: "Contains" },
                  { value: "incoming", label: "Links to" },
                  { value: "outgoing", label: "Linked from" },
                ]}
                onChange={(relation: Draft["relation"]) => {
                  const changedScope =
                    (draft.relation === "contains") !== (relation === "contains");
                  setDraft({
                    ...draft,
                    relation,
                    ...(changedScope ? { query: emptyGroup() } : {}),
                  });
                }}
              />
              {draft.relation === "contains" && (
                <RelatedEntrySelect
                  {...searchableSelectProps}
                  label="Entry type"
                  placeholder="Choose a type…"
                  value={draft.collection}
                  showSearch={{ optionFilterProp: "label" }}
                  options={collections.map((field) => ({
                    value: field.definition.id,
                    label: field.label,
                  }))}
                  onChange={(collection) =>
                    setDraft({ ...draft, collection, query: emptyGroup() })
                  }
                />
              )}
              {draft.relation !== "contains" && (
                <RelatedEntrySelect
                  label="Link scope"
                  value={draft.includeContents ? "whole" : "main"}
                  options={[
                    { value: "whole", label: "Whole entry" },
                    { value: "main", label: "Main entry only" },
                  ]}
                  onChange={(value) =>
                    setDraft({ ...draft, includeContents: value === "whole" })
                  }
                />
              )}
            </div>
            {draft.relation !== "contains" && (
              <Typography.Text type="secondary">
                {draft.relation === "incoming"
                  ? "Check links in each search result"
                  : "Check links in the related entry"}
                {draft.includeContents ? " and its contents." : " itself."}
              </Typography.Text>
            )}
            {scope !== undefined && (
              <>
                <div>
                  <Typography.Text strong>Related entry filters</Typography.Text>
                  <br />
                  <Typography.Text type="secondary">
                    {filterDescription(draft, scope)}
                  </Typography.Text>
                </div>
                {renderConditions(
                  draft.query,
                  (query) => setDraft({ ...draft, query }),
                  scope,
                )}
              </>
            )}
            {exceedsLinkLimit && (
              <Typography.Text role="status">
                Remove a link condition before adding another.
              </Typography.Text>
            )}
            <Checkbox
              checked={draft.excluded}
              onChange={(event) =>
                setDraft({ ...draft, excluded: event.target.checked })
              }
            >
              Exclude matching records
            </Checkbox>
          </div>
        )}
      </AtlasModal>
    </div>
  );
}
