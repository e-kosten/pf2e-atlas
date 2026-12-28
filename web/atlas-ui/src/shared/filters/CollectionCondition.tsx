import type { ReactNode } from "react";
import type { RuleGroupType } from "react-querybuilder";
import type { FilterEditorFieldView, FilterEditorView } from "../../generated/atlas";
import type { FilterPanelState } from "./filterControls";
import { CASTING_PREREQUISITES, COMPANION_PREREQUISITES } from "./queryBuilder";
import { compactOutcome, isCompactCollection } from "./collectionRules";
import {
  compactCastingSelection,
  compactCompanionSelection,
  companionCategoryField,
  spellField,
} from "./prerequisiteRules";
import { OutcomeInput } from "./OutcomeInput";
import { CollectionValueInput } from "./CollectionValueInput";
import { CastingPrerequisiteInput } from "./CastingPrerequisiteInput";
import { CompanionPrerequisiteInput } from "./CompanionPrerequisiteInput";

/** Use the full nested builder whenever a compact control can't represent the draft. */
export function CollectionCondition({
  field,
  fields,
  editor,
  workspace,
  query,
  excluded,
  canAddFacet,
  disabled,
  onChange,
  children,
}: {
  field: FilterEditorFieldView;
  fields: FilterEditorFieldView[];
  editor: FilterEditorView;
  workspace: FilterPanelState;
  query: RuleGroupType;
  excluded: boolean;
  canAddFacet: boolean;
  disabled?: boolean;
  onChange: (query: RuleGroupType) => void;
  children: ReactNode;
}) {
  const id = field.definition.id;
  const member = (memberId: string) =>
    fields.find(({ definition }) => definition.id === memberId);
  if (compactOutcome(id, query)) {
    return (
      <div className="filter-rule-value filter-collection-condition">
        <OutcomeInput
          key={id}
          field={field}
          editor={editor}
          workspace={workspace}
          query={query}
          canAddFacet={canAddFacet}
          excluded={excluded}
          onChange={onChange}
        />
      </div>
    );
  }

  function content() {
    if (id === COMPANION_PREREQUISITES) {
      const category = member(companionCategoryField);
      const selection = category && compactCompanionSelection(query, category);
      if (category && selection)
        return (
          <CompanionPrerequisiteInput
            field={category}
            query={query}
            selection={selection}
            disabled={disabled}
            onChange={onChange}
          />
        );
    }
    if (id === CASTING_PREREQUISITES) {
      const spell = member(spellField);
      const selection = compactCastingSelection(query);
      if (selection && spell)
        return (
          <CastingPrerequisiteInput
            selection={selection}
            field={spell}
            query={query}
            workspace={workspace}
            canAddFacet={canAddFacet}
            excluded={excluded}
            disabled={disabled}
            onChange={onChange}
          />
        );
    }
    const control = field.collection_control;
    if (
      control &&
      member(control.category_field_id) &&
      isCompactCollection(field, query)
    )
      return (
        <CollectionValueInput
          field={field}
          editor={editor}
          query={query}
          onChange={onChange}
          workspace={workspace}
        />
      );
    return children;
  }
  return <div className="filter-collection-condition">{content()}</div>;
}
