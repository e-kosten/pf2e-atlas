import { Button, Collapse, Tabs, Typography } from "antd";
import { useQuery } from "@tanstack/react-query";
import {
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { getCharacterImportDetails, getCharacterSheet } from "../../api/atlasApi";
import type {
  CharacterSheetResponse,
  CharacterSheetView,
  ImportDetailsView,
  ImportFieldView,
  PcAbilitySectionView,
  PcReferenceView,
  SheetGroupView,
  SheetRowView,
  SheetSectionKind,
} from "../../generated/atlas";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { referenceQueryMeta } from "../queries/referenceQueries";
import { ReferenceHelpLink } from "../records/ReferenceHelp";
import { landReadingTarget } from "../records/landReadingTarget";
import { FactRow } from "../records/presentationFacts";
import { ValueExplanation } from "../ui/ValueExplanation";
import { LoadingStatus } from "../ui/LoadingStatus";

import { CharacterSpellRanks } from "./CharacterSpellRanks";
import { CharacterCompanions } from "./CharacterCompanions";
import { CharacterInventory } from "./CharacterInventory";
import { CharacterProficiencies } from "./CharacterProficiencies";
import { CharacterProgression } from "./CharacterProgression";
import {
  characterSectionLabels,
  findHit,
  SheetFacts,
  SheetLabel,
  type SheetPresentation,
} from "./CharacterSheetParts";
import { CharacterStatus, visibleCharacterStatus } from "./CharacterStatus";
import { CharacterFind, sheetGroupKey, type CharacterFindMatch } from "./CharacterFind";

type SheetTab = SheetSectionKind | "details" | "review";
type SheetSnapshot = CharacterSheetResponse | CharacterSheetView;

function casterEvidence(snapshot: SheetSnapshot | undefined) {
  const sheet = snapshot && ("character_key" in snapshot ? snapshot.sheet : snapshot);
  const groups =
    sheet?.sections.find((section) => section.kind === "magic")?.groups ?? [];
  return groups.flatMap((group, index) => {
    if (!group.spell_ranks?.some((rank) => rank.prepared.length)) return [];
    return [
      {
        key: sheetGroupKey(group.label, index),
        signature: JSON.stringify({
          ...group,
          rows: group.rows.map((row) => ({ ...row, occurrence_id: undefined })),
        }),
      },
    ];
  });
}

function retainPreparations(
  open: string[],
  previous: SheetSnapshot,
  next: SheetSnapshot,
): string[] {
  if (
    !("character_key" in previous && "character_key" in next) ||
    previous.character_key !== next.character_key
  )
    return [];
  const before = casterEvidence(previous);
  const after = casterEvidence(next);
  return open.filter((key) => {
    const signature = before.find((group) => group.key === key)?.signature;
    return (
      signature !== undefined &&
      after.some((group) => group.key === key && group.signature === signature) &&
      before.filter((group) => group.signature === signature).length === 1 &&
      after.filter((group) => group.signature === signature).length === 1
    );
  });
}

export function CharacterSheet({
  emptySheetAction,
  encounter = false,
  abilitySections,
  sheet: draftSheet,
  documentFlow = false,
  draftDetails,
  priorDetailsChanged = false,
  saved,
  active = true,
  reviewSummary,
  generation,
  refreshCharacter,
  onRuleTarget,
}: {
  sheet?: CharacterSheetView;
  documentFlow?: boolean;
  draftDetails?: (signal: AbortSignal) => Promise<ImportDetailsView>;
  priorDetailsChanged?: boolean;
  emptySheetAction?: ReactNode;
  encounter?: boolean;
  active?: boolean;
  onRuleTarget?: SheetPresentation["onRuleTarget"];
  reviewSummary?: ReactNode;
  generation?: string;
} & (
  | {
      saved: PcReferenceView;
      refreshCharacter: () => Promise<number | undefined>;
      abilitySections?: never;
    }
  | {
      saved?: never;
      refreshCharacter?: never;
      abilitySections?: PcAbilitySectionView[];
    }
)) {
  const [selected, setSelected] = useState<SheetTab>("stats");
  const [preparations, setPreparations] = useState<{
    snapshot: SheetSnapshot;
    generation?: string;
    open: string[];
  }>();
  const anchorPrefix = useId();
  const findInputId = useId();
  const [landing, setLanding] = useState<{
    match: CharacterFindMatch;
    snapshot: SheetSnapshot;
    generation?: string;
  }>();
  const findFocus = useRef<{
    target: HTMLElement;
    snapshot: SheetSnapshot;
    generation?: string;
  }>(null);
  const sheetRoot = useRef<HTMLDivElement>(null);
  const draftId = useId();
  const characterKey = saved?.character_key;
  const revision = saved?.character_revision;
  const sheetQuery = useQuery({
    queryKey: ["character-sheet", characterKey, revision],
    queryFn: async ({ signal }) => {
      const response = await getCharacterSheet(characterKey!, signal);
      if (
        response.character_key !== characterKey ||
        response.character_revision !== revision
      ) {
        throw new Error(
          "The character changed. Review the latest character to continue.",
        );
      }
      return response;
    },
    enabled: active && characterKey !== undefined,
    placeholderData: (previous) =>
      previous?.character_key === characterKey ? previous : undefined,
    retry: false,
    meta: referenceQueryMeta,
  });
  const sheet = draftSheet ?? sheetQuery.data?.sheet;
  const snapshot = draftSheet ?? sheetQuery.data;
  const samePreparationScope =
    preparations?.snapshot === snapshot && preparations?.generation === generation;
  const openPreparations = samePreparationScope ? preparations?.open : undefined;
  if (preparations && !samePreparationScope) {
    const open =
      snapshot && preparations.generation === generation
        ? retainPreparations(preparations.open, preparations.snapshot, snapshot)
        : [];
    setPreparations(
      snapshot && open.length ? { snapshot, generation, open } : undefined,
    );
  }

  function setPreparationOpen(key: string, open: boolean) {
    if (!snapshot) return;
    const current = openPreparations ?? [];
    if (current.includes(key) === open) return;
    const keys = open ? [...current, key] : current.filter((group) => group !== key);
    setPreparations(keys.length ? { snapshot, generation, open: keys } : undefined);
  }

  const findMatch =
    landing?.snapshot === snapshot && landing?.generation === generation
      ? landing?.match
      : undefined;
  if (landing && !findMatch) setLanding(undefined);
  const highlightedRowId = findMatch?.rowId;
  const status = visibleCharacterStatus(sheet, !encounter);
  const hasSheetFacts = Boolean(
    sheet?.sections.some((section) => section.groups.length),
  );
  const showDetails = Boolean(sheet?.has_additional_details || priorDetailsChanged);
  const sections: SheetSectionKind[] = [
    "actions",
    "inventory",
    "magic",
    "progression",
    "companions",
    "proficiencies",
    "profile",
  ];
  const visibleSections = sections.filter((kind) =>
    sheet?.sections.some(
      (section) => section.kind === kind && section.groups.length > 0,
    ),
  );
  const visible = new Set<SheetTab>(["stats", ...visibleSections]);
  if (showDetails) visible.add("details");
  if (reviewSummary) visible.add("review");
  const selectedTab = visible.has(selected) ? selected : "stats";
  const detailsQuery = useQuery({
    queryKey: characterKey
      ? ["character-import-details", characterKey, revision]
      : ["draft-import-details", draftId, generation],
    queryFn: ({ signal }) =>
      draftDetails
        ? draftDetails(signal)
        : getCharacterImportDetails(characterKey!, revision!, signal),
    enabled: active && showDetails && selectedTab === "details",
    retry: false,
    gcTime: draftDetails ? 0 : undefined,
  });
  const linkSections = saved?.sections ?? abilitySections;
  const links = useMemo(
    () =>
      new Map(
        linkSections?.flatMap((section) =>
          section.abilities.map((ability) => [ability.ability_key, ability.record_key]),
        ),
      ),
    [linkSections],
  );

  useLayoutEffect(() => {
    const root = sheetRoot.current;
    if (!root) return;
    const owner = root.ownerDocument;
    const previous = findFocus.current;
    if (
      previous &&
      (previous.snapshot !== snapshot || previous.generation !== generation)
    ) {
      findFocus.current = null;
      const focused = owner.activeElement;
      if (
        active &&
        (focused === previous.target ||
          (!previous.target.isConnected && focused === owner.body))
      ) {
        const input = owner.getElementById(findInputId);
        const tab = root.querySelector<HTMLElement>(
          '[role="tab"][aria-selected="true"]',
        );
        (input ?? tab)?.focus({ preventScroll: true });
      }
    }
    if (!active || !findMatch || !snapshot) return;
    const frame = requestAnimationFrame(() => {
      const target = owner.getElementById(`${anchorPrefix}-${findMatch.rowId}`);
      if (!target || !root.contains(target)) return;
      target.focus({ preventScroll: true });
      if (owner.activeElement === target)
        findFocus.current = { target, snapshot, generation };
      const boundary = target.closest<HTMLElement>(
        '[role="dialog"], .reference-reader__scroll, .atlas-app:not(.atlas-app--document) > .atlas-app__content',
      );
      if (boundary) landReadingTarget(target, boundary);
      else target.scrollIntoView({ block: "nearest" });
    });
    const recordFocus = (event: FocusEvent) => {
      if (event.target !== findFocus.current?.target) findFocus.current = null;
    };
    const recordBlur = (event: FocusEvent) => {
      const focused = findFocus.current;
      if (!focused || event.target !== focused.target) return;
      // Chromium can dispatch focusout before React detaches a removed row.
      queueMicrotask(() => {
        if (
          findFocus.current === focused &&
          focused.target.isConnected &&
          owner.activeElement !== focused.target
        ) {
          findFocus.current = null;
        }
      });
    };
    owner.addEventListener("focusin", recordFocus);
    owner.addEventListener("focusout", recordBlur);
    return () => {
      cancelAnimationFrame(frame);
      owner.removeEventListener("focusin", recordFocus);
      owner.removeEventListener("focusout", recordBlur);
    };
  }, [active, anchorPrefix, findInputId, findMatch, generation, snapshot]);

  async function retryRead(refetch: () => Promise<unknown>) {
    if (!refreshCharacter || (await refreshCharacter()) === revision) await refetch();
  }

  function renderGroups(kind: SheetSectionKind, groups: SheetGroupView[]) {
    const presentation = {
      groups,
      links,
      generation,
      anchorPrefix,
      onRuleTarget,
      highlightedRowId,
    };
    if (kind === "inventory") return <CharacterInventory {...presentation} />;
    if (kind === "progression") return <CharacterProgression {...presentation} />;
    if (kind === "proficiencies") return <CharacterProficiencies {...presentation} />;
    if (kind === "companions") return <CharacterCompanions {...presentation} />;
    return (
      <div className={`character-sheet__groups character-sheet__groups--${kind}`}>
        <div className="character-sheet__group-stack">
          {groups.map((group, index) => {
            const key = sheetGroupKey(group.label, index);
            const rows =
              kind === "stats" && status.displacedRows.size > 0
                ? group.rows.filter((row) => !status.displacedRows.has(row))
                : group.rows;
            if (!rows.length && !group.spell_ranks?.length) return null;
            return (
              <SheetGroup
                key={key}
                group={rows.length === group.rows.length ? group : { ...group, rows }}
                links={links}
                generation={generation}
                anchorPrefix={anchorPrefix}
                onRuleTarget={onRuleTarget}
                highlightedRowId={highlightedRowId}
                actionGroup={kind === "actions"}
                checksGroup={kind === "stats"}
              >
                {group.spell_ranks?.length ? (
                  <CharacterSpellRanks
                    groupKey={key}
                    anchorPrefix={anchorPrefix}
                    highlightedRowId={highlightedRowId}
                    ranks={group.spell_ranks}
                    links={links}
                    generation={generation}
                    open={openPreparations?.includes(key) ?? false}
                    onOpenChange={(open) => setPreparationOpen(key, open)}
                  />
                ) : null}
              </SheetGroup>
            );
          })}
        </div>
      </div>
    );
  }

  function renderSection(kind: SheetSectionKind) {
    if (kind !== selectedTab && !sheet) return null;
    if (sheetQuery.error && !sheet)
      return (
        <ErrorNotice
          error={sheetQuery.error}
          title="Could not load character sheet"
          action={
            <Button onClick={() => void retryRead(sheetQuery.refetch)}>Retry</Button>
          }
        />
      );
    if (!sheet && saved && sheetQuery.isPending)
      return <LoadingStatus label="Loading character sheet…" />;
    if (!sheet && emptySheetAction)
      return (
        <>
          <p>
            {saved?.imported
              ? "This character has an abilities reference."
              : "No character sheet yet."}
          </p>
          {emptySheetAction}
        </>
      );
    if (!sheet)
      return (
        <p>
          {saved?.imported
            ? "This character has an abilities reference. Use New import from Pathbuilder on the character page to add the full sheet."
            : "Import a build from Pathbuilder to add a character sheet."}
        </p>
      );
    const groups = sheet.sections.find((section) => section.kind === kind)?.groups;
    const importedName = saved && saved.name !== sheet.name ? sheet.name : undefined;
    const showImportedLevel =
      saved?.imported && sheet.level !== undefined && sheet.level !== saved.level;
    return (
      <>
        {kind === "stats" && (importedName || showImportedLevel) && (
          <div className="character-sheet__snapshot">
            <Typography.Text type="secondary">
              {importedName ? (
                <>
                  Imported as <strong>{importedName}</strong>
                  {showImportedLevel && <> · Level {sheet.level}</>}
                </>
              ) : (
                <>Imported level {sheet.level}</>
              )}
            </Typography.Text>
          </div>
        )}
        {groups?.length ? (
          renderGroups(kind, groups)
        ) : (
          <>
            <p>No sheet details are available for this character.</p>
            {emptySheetAction}
          </>
        )}
      </>
    );
  }

  const stats = {
    key: "stats",
    label: characterSectionLabels.stats,
    children: <div className="character-sheet__pane">{renderSection("stats")}</div>,
  };
  return (
    <div
      ref={sheetRoot}
      className={`character-sheet character-sheet--shared${documentFlow ? " character-sheet--document" : ""}`}
    >
      {sheet?.status && (
        <CharacterStatus
          status={sheet.status}
          entries={status.entries}
          anchorPrefix={anchorPrefix}
          highlightedRowId={highlightedRowId}
        />
      )}
      {sheet && (hasSheetFacts || status.entries.length > 0) && (
        <div className="character-sheet__toolbar">
          <CharacterFind
            key={characterKey ?? generation ?? sheet.name}
            resetOnSheetChange={draftSheet !== undefined}
            inputId={findInputId}
            sheet={sheet}
            status={status}
            sectionLabels={characterSectionLabels}
            onMatch={(match) => {
              if (match.section !== "status") setSelected(match.section);
              if (match.preparedGroup) setPreparationOpen(match.preparedGroup, true);
              if (snapshot) setLanding({ match, snapshot, generation });
            }}
          />
        </div>
      )}
      {hasSheetFacts || visible.size > 1 ? (
        <Tabs
          className="character-sheet__tabs"
          size="small"
          activeKey={selectedTab}
          onChange={(tab) => {
            setLanding(undefined);
            findFocus.current = null;
            setSelected(tab as SheetTab);
            requestAnimationFrame(() => {
              const root = sheetRoot.current;
              const nav = root?.querySelector<HTMLElement>(".ant-tabs-nav");
              const pane = root?.querySelector(
                ".ant-tabs-content-active .character-sheet__pane",
              );
              const scroll = root
                ?.closest(".character-workspace")
                ?.closest(".atlas-app__content");
              if (
                !nav ||
                !pane ||
                !scroll ||
                getComputedStyle(nav).position !== "sticky"
              )
                return;
              const delta =
                pane.getBoundingClientRect().top - nav.getBoundingClientRect().bottom;
              if (delta < 0) scroll.scrollTop += delta;
            });
          }}
          items={[
            stats,
            ...visibleSections.map((kind) => ({
              key: kind,
              label: characterSectionLabels[kind],
              children: (
                <div className="character-sheet__pane">{renderSection(kind)}</div>
              ),
            })),
            ...(reviewSummary
              ? [
                  {
                    key: "review",
                    label: "Import summary",
                    children: (
                      <div className="character-sheet__pane">{reviewSummary}</div>
                    ),
                  },
                ]
              : []),
            ...(showDetails
              ? [
                  {
                    key: "details",
                    label: "Additional import details",
                    children: (
                      <div className="character-sheet__pane">
                        {detailsQuery.error && (
                          <ErrorNotice
                            error={detailsQuery.error}
                            title="Could not load import details"
                            action={
                              <Button
                                onClick={() => void retryRead(detailsQuery.refetch)}
                              >
                                Retry
                              </Button>
                            }
                          />
                        )}
                        {detailsQuery.isFetching && !detailsQuery.data && (
                          <LoadingStatus label="Loading import details…" />
                        )}
                        {detailsQuery.data && (
                          <ImportDetails details={detailsQuery.data} />
                        )}
                      </div>
                    ),
                  },
                ]
              : []),
          ]}
        />
      ) : (
        stats.children
      )}
    </div>
  );
}

function SheetGroup({
  group,
  links,
  generation,
  children,
  anchorPrefix,
  onRuleTarget,
  actionGroup,
  highlightedRowId,
  checksGroup,
}: SheetPresentation & {
  group: SheetGroupView;
  actionGroup: boolean;
  checksGroup: boolean;
  children?: ReactNode;
}) {
  if (group.kind === "focus_pool") {
    const points = group.rows[0]?.summary_value;
    if (points === undefined) return null;
    return (
      <p
        className="character-magic__focus-pool"
        data-character-find-hit={findHit(
          highlightedRowId,
          group.rows[0]?.occurrence_id,
        )}
        id={
          group.rows[0]?.occurrence_id
            ? `${anchorPrefix}-${group.rows[0].occurrence_id}`
            : undefined
        }
        tabIndex={-1}
      >
        <strong>{group.label}</strong> {points} {points === "1" ? "point" : "points"}
      </p>
    );
  }
  const lore = checksGroup && group.kind === "lore";
  const skills = group.kind === "skills" || lore;
  const quickChecks =
    group.kind === "attributes" || group.kind === "perception_and_saves";
  const compact = !skills && group.rows.every((row) => row.summary_value !== undefined);
  const items = group.rows.map((row, index) => {
    const content = (
      <SheetRow
        row={row}
        links={links}
        generation={generation}
        anchorPrefix={anchorPrefix}
        onRuleTarget={onRuleTarget}
        skill={skills}
        action={actionGroup}
      />
    );
    const key = row.occurrence_id ?? index;
    const hit = findHit(highlightedRowId, row.occurrence_id);
    return compact ? (
      <div key={key} data-character-find-hit={hit}>
        {content}
      </div>
    ) : (
      <li key={key} data-character-find-hit={hit}>
        {content}
      </li>
    );
  });
  const strikes = actionGroup && group.rows.some((row) => row.strike);
  return (
    <section
      aria-label={quickChecks || skills ? group.label : undefined}
      className={
        lore
          ? "character-sheet__skills character-sheet__lore"
          : skills
            ? "character-sheet__skills"
            : quickChecks
              ? "character-sheet__quick-checks"
              : undefined
      }
    >
      {!quickChecks && (
        <h3 className={skills ? "sr-only" : undefined}>{group.label}</h3>
      )}
      {strikes && (
        <div className="character-sheet__strike-labels" aria-hidden="true">
          <span>Strike</span>
          <span>Attack</span>
          <span>Damage</span>
        </div>
      )}
      {items.length > 0 &&
        (compact ? (
          <div className="record-fact-list">{items}</div>
        ) : (
          <ul
            className={skills ? "character-sheet__rank-list" : "character-sheet__rows"}
          >
            {items}
          </ul>
        ))}
      {children}
    </section>
  );
}

function SheetRow({
  row,
  links,
  generation,
  anchorPrefix,
  onRuleTarget,
  skill,
  action,
}: SheetPresentation & {
  row: SheetRowView;
  skill: boolean;
  action: boolean;
}) {
  const label = (
    <SheetLabel
      row={row}
      links={links}
      generation={generation}
      anchorPrefix={anchorPrefix}
      onRuleTarget={onRuleTarget}
    />
  );
  if (skill) {
    const rank = row.facts.find((fact) => fact.role === "rank")?.value;
    const recorded = row.facts.find((fact) => fact.role === "recorded_rank")?.value;
    const modifier = row.summary_value;
    const hasDetails = row.facts.some((fact) => fact.role !== "rank");
    const modifierValue = modifier ? (
      <span className="character-sheet__skill-number">{modifier}</span>
    ) : (
      <span aria-label="Modifier unavailable">—</span>
    );
    return (
      <div className="character-sheet__skill">
        <strong>{label}</strong>
        <small>{rank ?? (recorded ? `${recorded} (recorded)` : "Unknown")}</small>
        {hasDetails ? (
          <ValueExplanation
            label={`Show details for ${row.label}`}
            title={row.label}
            content={(dismiss, returnFocus) => (
              <SheetFacts
                facts={row.facts.filter((fact) => fact.role !== "base_modifier")}
                className="character-sheet__skill-breakdown"
                onReferenceOpen={dismiss}
                onReferenceReturn={returnFocus}
              />
            )}
          >
            {modifierValue}
          </ValueExplanation>
        ) : (
          modifierValue
        )}
      </div>
    );
  }
  if (row.summary_value !== undefined) {
    const hasDetails =
      row.facts.length > 1 ||
      (row.facts.length === 1 && row.facts[0].value !== row.summary_value);
    return (
      <FactRow label={label}>
        {(!hasDetails || row.summary_help) && (
          <ReferenceHelpLink help={row.summary_help} generation={generation}>
            {row.summary_value}
          </ReferenceHelpLink>
        )}
        {hasDetails && (
          <ValueExplanation
            label={`Show details for ${row.label}`}
            title={row.label}
            content={<SheetFacts facts={row.facts} />}
            iconOnly={Boolean(row.summary_help)}
          >
            {row.summary_value}
          </ValueExplanation>
        )}
      </FactRow>
    );
  }
  const origin = row.granted_by && row.granted_by.label !== row.label && (
    <span className="character-sheet__grant">
      Granted by{" "}
      <ReferenceHelpLink
        help={{
          definition_key: null,
          destination: { kind: "record", navigation: row.granted_by.navigation },
        }}
        generation={generation}
      >
        {row.granted_by.label}
      </ReferenceHelpLink>
    </span>
  );
  if (row.strike) {
    const { attack, damage } = row.strike;
    return (
      <div className="character-sheet__strike">
        <strong className="character-sheet__action-title">{label}</strong>
        {attack !== undefined && (
          <span
            className="character-sheet__strike-attack"
            aria-label={`Attack ${attack >= 0 ? "+" : ""}${attack}`}
          >
            <small>Attack</small>
            <strong>
              {attack >= 0 ? "+" : ""}
              {attack}
            </strong>
          </span>
        )}
        {damage.length > 0 && (
          <dl className="character-sheet__strike-damage">
            {damage.map((part, index) => (
              <div key={index}>
                <dt
                  className={
                    part.label === "Damage" || part.label === "Weapon damage"
                      ? "character-sheet__strike-ordinary-label"
                      : undefined
                  }
                >
                  {part.label}
                </dt>
                <dd>{part.display_value ?? part.value}</dd>
              </div>
            ))}
          </dl>
        )}
        <SheetFacts facts={row.facts} className="character-sheet__strike-context" />
      </div>
    );
  }
  if (action) {
    return (
      <div className="character-sheet__action">
        <div>
          <strong className="character-sheet__action-title">{label}</strong>
          {origin}
        </div>
        <SheetFacts facts={row.facts} className="character-sheet__action-facts" />
      </div>
    );
  }
  return (
    <>
      <strong className={row.action_cost ? "character-sheet__action-title" : undefined}>
        {label}
      </strong>
      {origin}
      <SheetFacts facts={row.facts} />
    </>
  );
}

function ImportDetails({ details }: { details: ImportDetailsView }) {
  const previous = details.previous_fields ?? [];
  if (!previous.length) {
    return <ImportFields fields={details.fields} showSingleCollection />;
  }
  if (!details.fields.length) {
    return (
      <>
        <p>These details appear in the previous import only.</p>
        <ImportFields fields={previous} showSingleCollection />
      </>
    );
  }
  return (
    <Collapse
      defaultActiveKey={["incoming"]}
      items={[
        {
          key: "incoming",
          label: "Incoming import",
          children: <ImportFields fields={details.fields} />,
        },
        {
          key: "previous",
          label: "Previous import",
          children: <ImportFields fields={previous} />,
        },
      ]}
    />
  );
}

function ImportFields({
  fields,
  showSingleCollection = false,
}: {
  fields: ImportFieldView[];
  showSingleCollection?: boolean;
}) {
  const [onlyField] = fields;
  if (showSingleCollection && fields.length === 1 && onlyField?.collection) {
    return (
      <section className="character-sheet__import-collection">
        <h3>{onlyField.display_label ?? onlyField.label}</h3>
        <ImportFields fields={onlyField.children} />
      </section>
    );
  }
  return (
    <ul className="character-sheet__details">
      {fields.map((field, index) => {
        const label = field.display_label ?? field.label;
        return (
          <li key={`${field.label}-${index}`}>
            {field.collection ? (
              <ImportCollection field={field} label={label} />
            ) : field.scalar_kind === "source_fragment" ? (
              <details>
                <summary>{label}</summary>
                <pre className="character-sheet__source-fragment">{field.value}</pre>
              </details>
            ) : (
              <FactRow label={label}>
                {field.scalar_kind === "text" &&
                field.value !== undefined &&
                /^(?:true|false|null|-?\d+(?:\.\d+)?(?:e[+-]?\d+)?)$/i.test(field.value)
                  ? JSON.stringify(field.value)
                  : field.value}
              </FactRow>
            )}
          </li>
        );
      })}
    </ul>
  );
}

function ImportCollection({ field, label }: { field: ImportFieldView; label: string }) {
  const [opened, setOpened] = useState(false);
  return (
    <details
      onToggle={(event) => {
        if (event.currentTarget.open) setOpened(true);
      }}
    >
      <summary>{label}</summary>
      {opened && <ImportFields fields={field.children} />}
    </details>
  );
}
