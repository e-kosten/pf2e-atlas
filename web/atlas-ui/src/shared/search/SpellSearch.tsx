import {
  createContext,
  useContext,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
} from "react";
import { Button, Space, Typography } from "antd";
import { CloseOutlined, InfoCircleOutlined } from "@ant-design/icons";
import { classBranch, onAcquisition } from "../records/spellOffer";
import { isPrimaryActivation } from "../../app/navigation";
import { AtlasTooltip } from "../ui/AtlasTooltip";
import { FilterEditorPopover } from "../ui/pickers/FilterEditorPopover";
import { restoreOverlayFocus } from "../ui/overlays/restoreOverlayFocus";
import { AtlasButtonLink, AtlasLink } from "../../app/AtlasLink";
import { progressionDestination, searchDestination } from "../../app/destinations";
import type { SpellSearchScope, SpellSearchView } from "../../generated/atlas";
import { searchStateQueryString, type SearchFormState } from "../filters/searchState";

export const SpellMatches = createContext<SpellSearchView | undefined>(undefined);

export function SpellSearchNote({ recordKey }: { recordKey: string }) {
  const match = useContext(SpellMatches)?.members.find(
    (m) => m.record_key === recordKey,
  );
  if (!match) return null;
  return (
    <div className="spell-search-note">
      {match.qualifications.join(" ")}{" "}
      <AtlasLink
        {...progressionDestination(
          { kind: "record", record_key: recordKey, visit_scope: match.visit_scope },
          "list",
        )}
      >
        Progression
      </AtlasLink>
    </div>
  );
}

// A source restricts the entire search, independently of the editable clauses.
// Keep just its checked description across pending requests for the same visit.
export function SpellSearchScopeChip({
  scope,
  search,
  offer,
  profile,
  unavailable,
  onRemove,
}: {
  scope: SpellSearchScope;
  search: SearchFormState;
  offer?: SpellSearchView;
  profile?: string | null;
  unavailable: boolean;
  onRemove: () => void;
}) {
  const [previous, setPrevious] =
    useState<Pick<SpellSearchView, "source" | "candidates">>();
  const current = unavailable ? undefined : (offer ?? previous);
  if (
    current?.source !== previous?.source ||
    current?.candidates !== previous?.candidates
  )
    setPrevious(current && { source: current.source, candidates: current.candidates });

  const id = useId();
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const dialog = useRef<HTMLElement>(null);
  const focusAtOpen = useRef<Element | null>(null);
  function changeOpen(next: boolean) {
    if (next) focusAtOpen.current = document.activeElement;
    else restoreOverlayFocus(trigger.current, dialog.current);
    setOpen(next);
  }
  function closeOnEscape(event: KeyboardEvent<HTMLElement>) {
    if (open && event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      changeOpen(false);
    }
  }

  const provider = current?.source.provider.label;
  const choice = current?.source.choice;
  const spell = choice?.step?.spell;
  const level = spell?.scheduled_level;
  const rank = spell?.graph;
  const branch = !rank && spell?.tradition_branch && classBranch(spell);
  return (
    <Space.Compact
      size="small"
      className="spell-source applied-filter-chip-group"
      role="group"
      aria-label="Spell source"
    >
      <FilterEditorPopover
        open={open}
        onOpenChange={changeOpen}
        afterOpenChange={(shown) => {
          if (shown && open && document.activeElement === focusAtOpen.current)
            dialog.current?.focus({ preventScroll: true });
        }}
        styles={{ root: { width: "min(360px, calc(100vw - 32px))" } }}
        content={
          <section
            className="spell-source__details"
            ref={dialog}
            id={id}
            role="dialog"
            aria-label="Spell source"
            tabIndex={-1}
            onKeyDownCapture={closeOnEscape}
          >
            {current ? (
              <>
                <strong>{provider}</strong>
                {branch && <div>{branch}</div>}
                {rank ? (
                  <div>
                    <div>{rank.label}</div>
                    <Typography.Text type="secondary">{rank.timing}</Typography.Text>
                  </div>
                ) : level != null ? (
                  <div>Level {level}</div>
                ) : onAcquisition(spell) ? (
                  <div>When you gain this feature</div>
                ) : null}
                <div>{(rank?.details ?? choice?.qualifications)?.join(" ")}</div>
                <Typography.Text type="secondary">
                  {current.candidates} potential{" "}
                  {current.candidates === 1 ? "spell" : "spells"} before filters
                </Typography.Text>
                <AtlasLink
                  {...progressionDestination(
                    {
                      kind: "requirement",
                      key: scope.key,
                      visit_scope: scope.visit_scope,
                    },
                    rank ? "graph" : "list",
                  )}
                >
                  View progression
                </AtlasLink>
              </>
            ) : (
              <div>
                {unavailable ? "Spell source unavailable." : "Checking spell source…"}
              </div>
            )}
          </section>
        }
      >
        <Button
          ref={trigger}
          className="spell-source__info applied-filter-chip"
          color="default"
          variant="filled"
          aria-haspopup="dialog"
          aria-controls={open ? id : undefined}
          aria-expanded={open}
          onKeyDown={closeOnEscape}
        >
          <span className="spell-source__label">
            {provider ? "From " + provider : "Spell source"}
          </span>
          <InfoCircleOutlined aria-hidden />
        </Button>
      </FilterEditorPopover>
      <AtlasTooltip title="Remove spell source and keep filters">
        <AtlasButtonLink
          {...searchDestination({
            query: searchStateQueryString(
              { ...search, spellOffer: undefined },
              profile,
            ),
          })}
          state={true}
          color="default"
          variant="filled"
          className="applied-filter-chip"
          icon={<CloseOutlined />}
          aria-label="Remove spell source and keep filters"
          onClick={(event) => {
            if (isPrimaryActivation(event)) onRemove();
          }}
        />
      </AtlasTooltip>
    </Space.Compact>
  );
}
