import { Button, Flex, Select, Typography } from "antd";
import { DownOutlined } from "@ant-design/icons";
import { useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { FilterEditorFieldView, QueryPredicate } from "../../generated/atlas";
import { restoreOverlayFocus } from "../ui/overlays/restoreOverlayFocus";
import { FilterEditorPopover } from "../ui/pickers/FilterEditorPopover";
import { RetainedQuickFilterChip } from "./SearchQuickFields";
import {
  skillPrerequisiteLabel,
  skillPrerequisitePredicate,
  skillPrerequisiteSelection,
} from "./skillPrerequisites";

export function SkillPrerequisiteFilter({
  field,
  memberFields,
  clause,
  pending,
  keepEditing,
  selectionContainer,
  onChange,
}: {
  field: FilterEditorFieldView;
  memberFields: FilterEditorFieldView[];
  clause: QueryPredicate | null;
  pending: boolean;
  keepEditing: boolean;
  selectionContainer?: HTMLElement | null;
  onChange: (clause: QueryPredicate | null) => void;
}) {
  const selected = skillPrerequisiteSelection(clause);
  const [draft, setDraft] = useState<typeof selected>(null);
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const dialog = useRef<HTMLElement>(null);
  const focusAtOpen = useRef<Element | null>(null);
  const title = useId();
  const options = (path: string) =>
    memberFields
      .find((member) => member.definition.path === path)
      ?.choices.flatMap(({ value, label }) =>
        typeof value === "string" ? [{ value, label }] : [],
      ) ?? [];

  function changeOpen(next: boolean) {
    if (next) {
      if (pending) return;
      setDraft(selected);
      focusAtOpen.current = document.activeElement;
    } else {
      restoreOverlayFocus(trigger.current, dialog.current);
    }
    setOpen(next);
  }

  return (
    <>
      <FilterEditorPopover
        open={open}
        onOpenChange={changeOpen}
        afterOpenChange={(shown) => {
          if (shown && open && document.activeElement === focusAtOpen.current)
            dialog.current?.focus({ preventScroll: true });
        }}
        styles={{ root: { width: "min(280px, calc(100vw - 32px))" } }}
        title={<span id={title}>{field.label}</span>}
        content={
          <section
            role="dialog"
            aria-labelledby={title}
            tabIndex={-1}
            ref={dialog}
            onKeyDownCapture={(event) => {
              if (event.key !== "Escape") return;
              if (
                event.target instanceof Element &&
                event.target.closest('[role="combobox"][aria-expanded="true"]')
              )
                return;
              event.preventDefault();
              event.stopPropagation();
              changeOpen(false);
            }}
          >
            <Flex vertical gap="small">
              <Typography.Text>Skill</Typography.Text>
              <Select
                aria-label="Prerequisite skill"
                value={draft?.skill}
                placeholder="Choose a skill"
                options={options("skill")}
                onChange={(skill) => setDraft({ skill, rank: draft?.rank })}
                showSearch={{ optionFilterProp: "label" }}
                virtual={false}
              />
              <Typography.Text>Required rank</Typography.Text>
              <Select
                aria-label="Required rank"
                value={draft?.rank ?? ""}
                disabled={!draft}
                options={[{ value: "", label: "Any rank" }, ...options("rank")]}
                onChange={(rank) => {
                  if (draft) setDraft({ ...draft, rank: rank || undefined });
                }}
                virtual={false}
              />
              <Button
                type="primary"
                disabled={!draft || pending}
                style={{ alignSelf: "flex-end" }}
                onClick={() => {
                  if (!draft) return;
                  onChange(skillPrerequisitePredicate(draft));
                  changeOpen(false);
                }}
              >
                Apply
              </Button>
            </Flex>
          </section>
        }
      >
        <Button
          ref={trigger}
          disabled={pending && !open && !keepEditing}
          aria-disabled={(pending && !open && keepEditing) || undefined}
          color={selected ? "primary" : "default"}
          variant="outlined"
          aria-haspopup="dialog"
          aria-expanded={open}
          icon={<DownOutlined aria-hidden="true" />}
          iconPlacement="end"
          onKeyDown={(event) => {
            if (open && event.key === "Escape") changeOpen(false);
          }}
        >
          {field.label}
        </Button>
      </FilterEditorPopover>
      {clause &&
        selected &&
        selectionContainer &&
        createPortal(
          <RetainedQuickFilterChip
            field={field}
            clause={clause}
            rangeLabel={skillPrerequisiteLabel(clause)}
            disabled={pending}
            onRemove={(event) => {
              restoreOverlayFocus(trigger.current, event.currentTarget);
              onChange(null);
            }}
          />,
          selectionContainer,
        )}
    </>
  );
}
