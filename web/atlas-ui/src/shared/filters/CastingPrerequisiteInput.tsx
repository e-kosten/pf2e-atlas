import { Tag } from "antd";
import { useRef } from "react";
import type { RuleGroupType } from "react-querybuilder";
import type { FilterEditorFieldView } from "../../generated/atlas";
import { restoreOverlayFocus } from "../ui/overlays/restoreOverlayFocus";
import { CompactSelect } from "../ui/pickers/CompactSelect";
import { FilterValueInput } from "./FilterValueInput";
import type { FilterPanelState } from "./filterControls";
import {
  modes,
  accessOptions,
  castingModeQuery,
  castingSpellQuery,
  type CastingSelection,
} from "./prerequisiteRules";
import { existingClauseId } from "./useFilterDiscovery";

export function CastingPrerequisiteInput({
  selection,
  field,
  query,
  workspace,
  canAddFacet,
  excluded,
  disabled,
  onChange,
}: {
  selection: CastingSelection;
  field: FilterEditorFieldView;
  query: RuleGroupType;
  workspace: FilterPanelState;
  canAddFacet: boolean;
  excluded: boolean;
  disabled?: boolean;
  onChange: (query: RuleGroupType) => void;
}) {
  const { mode, spell, access } = selection;
  const spellControl = useRef<HTMLDivElement>(null);
  const accessLabel = accessOptions.find((option) => option.value === access)?.label;
  const clauseId = spell?.id ?? null;
  const context = workspace.filterDiscoveryContext;
  const countContext = context && {
    ...context,
    expected_artifact_generation:
      context.expected_artifact_generation ??
      workspace.filterEditor?.artifact_generation,
  };
  const countsEnabled =
    !excluded &&
    workspace.filterCountsEnabled !== false &&
    (canAddFacet || !!existingClauseId(workspace.filterDiscoveryContext, clauseId));
  return (
    <div className="filter-collection-compact">
      <div className="filter-casting-operands">
        <CompactSelect
          aria-label="Casting requirement"
          placeholder="Choose requirement…"
          virtual={false}
          options={[...modes]}
          value={mode}
          disabled={disabled}
          onChange={(next) => {
            const choice = modes.find((entry) => entry.value === next);
            if (choice && choice.value !== mode)
              onChange(castingModeQuery(query, choice.value));
          }}
        />
        {mode === "spell" && (
          <div className="filter-casting-spell" ref={spellControl}>
            <FilterValueInput
              field={field}
              operator="eq"
              value={spell?.value}
              onChange={(value) =>
                onChange(
                  castingSpellQuery(
                    query,
                    typeof value === "string" ? value : "",
                    access,
                  ),
                )
              }
              scope={workspace.vocabularyScope ?? { kind: "artifact" }}
              countContext={countContext}
              allowUnaddressedMember={canAddFacet && !spell?.value}
              countQueryKey={workspace.filterCountQueryKey}
              countLimit={workspace.filterEditor?.limits.literal_list ?? 0}
              clauseId={clauseId}
              countsEnabled={countsEnabled}
            />
          </div>
        )}
      </div>
      {spell?.value && accessLabel && (
        <Tag
          className="filter-casting-access"
          closable={!disabled && { "aria-label": "Remove spell access requirement" }}
          onClose={(event) => {
            event.preventDefault();
            restoreOverlayFocus(
              () => spellControl.current?.querySelector("button") ?? null,
              event.currentTarget,
            );
            onChange(castingSpellQuery(query, String(spell.value)));
          }}
        >
          {accessLabel}
        </Tag>
      )}
    </div>
  );
}
