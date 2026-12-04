import { Button, Collapse, Tabs, Typography } from "antd";
import { useQuery } from "@tanstack/react-query";
import { useId, useLayoutEffect, useMemo, useState, type ReactNode } from "react";
import { getCharacterImportDetails, getCharacterSheet } from "../../api/atlasApi";
import type {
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
import { CharacterInventory } from "./CharacterInventory";
import { CharacterProgression } from "./CharacterProgression";
import { SheetFacts, SheetLabel, type SheetPresentation } from "./CharacterSheetParts";
import { CharacterStatus } from "./CharacterStatus";
import { CharacterFind, sheetGroupKey } from "./CharacterFind";

type SheetTab = SheetSectionKind | "abilities" | "details" | "review";
const sectionLabels: Record<SheetSectionKind, string> = {
  actions: "Actions",
  stats: "Checks",
  progression: "Progression",
  magic: "Magic",
  inventory: "Inventory",
  companions: "Companions",
  proficiencies: "Proficiencies",
};

export function SavedCharacterSheet({
  character,
  headingLevel,
  defaultTab,
  emptySheetAction,
  encounter = false,
  abilityRoute,
  abilities,
  active = true,
  refreshCharacter,
}: {
  character: PcReferenceView;
  headingLevel?: number;
  emptySheetAction?: ReactNode;
  encounter?: boolean;
  refreshCharacter: () => Promise<number | undefined>;
  defaultTab: "stats" | "abilities";
  abilityRoute?: { active: boolean; close: () => void };
  abilities: (active: boolean, target?: string) => ReactNode;
  active?: boolean;
}) {
  return (
    <CharacterSheet
      defaultTab={defaultTab}
      headingLevel={headingLevel}
      abilityRoute={abilityRoute}
      abilitySections={character.sections}
      abilities={(visible, target) => abilities(visible && active, target)}
      saved={character}
      emptySheetAction={emptySheetAction}
      encounter={encounter}
      refreshCharacter={refreshCharacter}
      active={active}
    />
  );
}

export function CharacterSheet({
  defaultTab,
  headingLevel,
  emptySheetAction,
  encounter = false,
  abilityRoute,
  abilitySections = [],
  abilities = () => null,
  sheet: draftSheet,
  documentFlow = false,
  draftDetails,
  priorDetailsChanged = false,
  saved,
  active = true,
  reviewSummary,
  generation,
  refreshCharacter,
}: {
  defaultTab: "stats" | "abilities";
  headingLevel?: number;
  abilityRoute?: { active: boolean; close: () => void };
  abilitySections?: PcAbilitySectionView[];
  abilities?: (active: boolean, target?: string) => ReactNode;
  sheet?: CharacterSheetView;
  documentFlow?: boolean;
  draftDetails?: (signal: AbortSignal) => Promise<ImportDetailsView>;
  priorDetailsChanged?: boolean;
  saved?: PcReferenceView;
  emptySheetAction?: ReactNode;
  encounter?: boolean;
  refreshCharacter?: () => Promise<number | undefined>;
  active?: boolean;
  reviewSummary?: ReactNode;
  generation?: string;
}) {
  const [selected, setSelected] = useState<SheetTab>(() =>
    abilityRoute?.active ? "abilities" : defaultTab,
  );
  // Revision-keyed sheet reads can briefly unmount the Magic pane during a refresh.
  const [openPreparations, setOpenPreparations] = useState<string[]>([]);
  const skillsHeadingId = useId();
  const anchorPrefix = useId();
  const [landing, setLanding] = useState<string>();
  const [ruleTarget, setRuleTarget] = useState<string>();
  function openRuleTarget(key: string) {
    setRuleTarget(key);
    setSelected("abilities");
  }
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
  const defenseRows = sheet?.sections
    .find((section) => section.kind === "stats")
    ?.groups.find((group) => group.label === "Defenses & movement")?.rows;
  const hpRow = defenseRows?.find((row) => row.label === "Max HP");
  const acRow = defenseRows?.find((row) => row.label === "AC");
  const hasReference = abilitySections.some((section) => section.abilities.length);
  const hasSheetFacts = Boolean(
    sheet?.sections.some((section) => section.groups.length),
  );
  const showAbilities = Boolean(
    abilityRoute?.active ||
    (hasReference && (!hasSheetFacts || selected === "abilities")),
  );
  const showDetails = Boolean(sheet?.has_additional_details || priorDetailsChanged);
  const sections: SheetSectionKind[] = [
    "actions",
    "inventory",
    "magic",
    "progression",
    "companions",
    "proficiencies",
  ];
  const visibleSections = sections.filter((kind) =>
    sheet?.sections.some(
      (section) => section.kind === kind && section.groups.length > 0,
    ),
  );
  const visible = new Set<SheetTab>(["stats", ...visibleSections]);
  if (showAbilities) visible.add("abilities");
  if (showDetails) visible.add("details");
  if (reviewSummary) visible.add("review");
  const selectedTab = abilityRoute?.active
    ? "abilities"
    : visible.has(selected)
      ? selected
      : "stats";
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
  const links = useMemo(
    () =>
      new Map(
        abilitySections.flatMap((section) =>
          section.abilities.map((ability) => [ability.ability_key, ability.record_key]),
        ),
      ),
    [abilitySections],
  );

  useLayoutEffect(() => {
    if (!landing) return;
    const frame = requestAnimationFrame(() => {
      const target = document.getElementById(`${anchorPrefix}-${landing}`);
      if (!target) return;
      target.focus({ preventScroll: true });
      const boundary = target.closest<HTMLElement>(
        '[role="dialog"], .atlas-app__content',
      );
      if (boundary) landReadingTarget(target, boundary);
      else target.scrollIntoView({ block: "nearest" });
      setLanding(undefined);
    });
    return () => cancelAnimationFrame(frame);
  }, [anchorPrefix, landing, openPreparations, selectedTab]);

  async function retryRead(refetch: () => Promise<unknown>) {
    if (!refreshCharacter || (await refreshCharacter()) === revision) await refetch();
  }

  function renderGroups(kind: SheetSectionKind, groups: SheetGroupView[]) {
    if (kind === "inventory")
      return (
        <CharacterInventory
          groups={groups}
          links={links}
          generation={generation}
          anchorPrefix={anchorPrefix}
          onRuleTarget={openRuleTarget}
        />
      );
    if (kind === "progression")
      return (
        <CharacterProgression
          groups={groups}
          links={links}
          generation={generation}
          anchorPrefix={anchorPrefix}
          onRuleTarget={openRuleTarget}
        />
      );
    return (
      <div className={`character-sheet__groups character-sheet__groups--${kind}`}>
        <div className="character-sheet__group-stack">
          {groups.map((group, index) => {
            const key = sheetGroupKey(group.label, index);
            const rows =
              group.label === "Defenses & movement"
                ? group.rows.filter(
                    (row) =>
                      !(
                        (row.label === "AC" && sheet?.status?.armor_class) ||
                        (row.label === "Max HP" && sheet?.status?.max_hp !== undefined)
                      ),
                  )
                : group.rows;
            if (!rows.length && !group.spell_ranks?.length) return null;
            return (
              <SheetGroup
                key={key}
                group={rows === group.rows ? group : { ...group, rows }}
                links={links}
                generation={generation}
                anchorPrefix={anchorPrefix}
                onRuleTarget={openRuleTarget}
                actionGroup={kind === "actions"}
                headingId={group.kind === "skills" ? skillsHeadingId : undefined}
              >
                {group.spell_ranks?.length ? (
                  <CharacterSpellRanks
                    groupKey={key}
                    anchorPrefix={anchorPrefix}
                    ranks={group.spell_ranks}
                    links={links}
                    generation={generation}
                    open={openPreparations.includes(key)}
                    onOpenChange={(open) =>
                      setOpenPreparations((current) =>
                        open
                          ? [...current, key]
                          : current.filter((entry) => entry !== key),
                      )
                    }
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
      saved?.imported && sheet.level !== undefined && sheet.level !== headingLevel;
    const hasSkills = groups?.some(
      (group) => group.kind === "skills" && group.rows.length > 0,
    );
    return (
      <>
        {kind === "stats" && (importedName || showImportedLevel || hasSkills) && (
          <div className="character-sheet__snapshot">
            {(importedName || showImportedLevel) && (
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
            )}
            {hasSkills && (
              <Typography.Link
                className="character-sheet__skills-jump"
                href={`#${skillsHeadingId}`}
                onClick={(event) => {
                  event.preventDefault();
                  const heading = document.getElementById(skillsHeadingId);
                  if (!heading) return;
                  heading.focus({ preventScroll: true });
                  const boundary = heading.closest<HTMLElement>(
                    '[role="dialog"], .atlas-app__content',
                  );
                  if (boundary) landReadingTarget(heading, boundary);
                  else heading.scrollIntoView({ block: "start" });
                }}
              >
                Jump to Skills
              </Typography.Link>
            )}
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
    label: sectionLabels.stats,
    children: <div className="character-sheet__pane">{renderSection("stats")}</div>,
  };
  if (
    saved &&
    !saved.imported &&
    !hasSheetFacts &&
    visible.size === 1 &&
    emptySheetAction
  ) {
    return <div className="character-sheet">{stats.children}</div>;
  }
  const lookup = {
    key: "abilities",
    label: "Rule links",
    children: abilities(selectedTab === "abilities", ruleTarget),
  };
  return (
    <div
      className={`character-sheet character-sheet--shared${documentFlow ? " character-sheet--document" : ""}`}
    >
      {sheet?.status && (
        <CharacterStatus
          status={sheet.status}
          hpRow={hpRow}
          acRow={acRow}
          anchorPrefix={anchorPrefix}
          includeHp={!encounter}
        />
      )}
      {sheet && hasSheetFacts && (
        <div className="character-sheet__toolbar">
          <CharacterFind
            key={JSON.stringify([characterKey ?? sheet.name, revision, generation])}
            sheet={sheet}
            excludeRowId={
              encounter && sheet.status.max_hp !== undefined
                ? hpRow?.occurrence_id
                : undefined
            }
            sectionLabels={sectionLabels}
            onMatch={(match) => {
              if (abilityRoute?.active) abilityRoute.close();
              setSelected(match.section);
              setRuleTarget(undefined);
              if (match.preparedGroup) {
                const group = match.preparedGroup;
                setOpenPreparations((current) =>
                  current.includes(group) ? current : [...current, group],
                );
              }
              setLanding(match.rowId);
            }}
          />
          {hasReference && selectedTab !== "abilities" && (
            <Button onClick={() => setSelected("abilities")}>Rule links</Button>
          )}
        </div>
      )}
      <Tabs
        className="character-sheet__tabs"
        size="small"
        activeKey={selectedTab}
        onChange={(tab) => {
          setSelected(tab as SheetTab);
          if (tab !== "abilities") setRuleTarget(undefined);
          if (abilityRoute?.active && tab !== "abilities") abilityRoute.close();
        }}
        items={[
          ...(showAbilities
            ? defaultTab === "stats"
              ? [stats, lookup]
              : [lookup, stats]
            : [stats]),
          ...visibleSections.map((kind) => ({
            key: kind,
            label: sectionLabels[kind],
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
    </div>
  );
}

function SheetGroup({
  group,
  links,
  generation,
  headingId,
  children,
  anchorPrefix,
  onRuleTarget,
  actionGroup,
}: SheetPresentation & {
  group: SheetGroupView;
  actionGroup: boolean;
  headingId?: string;
  children?: ReactNode;
}) {
  if (group.kind === "focus_pool") {
    const points = group.rows[0]?.summary_value;
    if (points === undefined) return null;
    return (
      <p
        className="character-magic__focus-pool"
        id={
          anchorPrefix && group.rows[0]?.occurrence_id
            ? `${anchorPrefix}-${group.rows[0].occurrence_id}`
            : undefined
        }
        tabIndex={-1}
      >
        <strong>{group.label}</strong> {points} {points === "1" ? "point" : "points"}
      </p>
    );
  }
  const skills = group.kind === "skills";
  const aligned = skills || group.kind === "proficiencies";
  const compact =
    !aligned && group.rows.every((row) => row.summary_value !== undefined);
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
    const key = `${row.label}-${index}`;
    return compact ? <div key={key}>{content}</div> : <li key={key}>{content}</li>;
  });
  return (
    <section
      className={
        skills
          ? "character-sheet__skills"
          : group.label === "Perception & saves"
            ? "character-sheet__saves"
            : ["Character details", "Attributes", "Ability scores"].includes(
                  group.label,
                )
              ? "character-sheet__profile"
              : undefined
      }
    >
      <h3 id={headingId} tabIndex={headingId ? -1 : undefined}>
        {group.label}
      </h3>
      {items.length > 0 &&
        (compact ? (
          <div className="record-fact-list">{items}</div>
        ) : (
          <ul
            className={aligned ? "character-sheet__rank-list" : "character-sheet__rows"}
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
    const rank = row.facts.find((fact) => fact.label === "Rank")?.value;
    const modifier = row.facts.find((fact) => fact.label === "Base modifier")?.value;
    return (
      <div className="character-sheet__skill">
        <strong>{label}</strong>
        <small>{rank ?? "Unknown"}</small>
        {modifier ? (
          <ValueExplanation
            label={`Show details for ${row.label}`}
            title={row.label}
            content={<SheetFacts facts={row.facts} />}
          >
            {modifier}
          </ValueExplanation>
        ) : (
          <span aria-label="Modifier unavailable">—</span>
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
        {hasDetails ? (
          <ValueExplanation
            label={`Show details for ${row.label}`}
            title={row.label}
            content={<SheetFacts facts={row.facts} />}
          >
            {row.summary_value}
          </ValueExplanation>
        ) : (
          <ReferenceHelpLink help={row.summary_help} generation={generation}>
            {row.summary_value}
          </ReferenceHelpLink>
        )}
      </FactRow>
    );
  }
  const origin = row.granted_by && (
    <span className="character-sheet__grant">
      {row.granted_by.label === row.label ? null : "Granted by "}
      <ReferenceHelpLink
        help={{
          definition_key: null,
          destination: { kind: "record", navigation: row.granted_by.navigation },
        }}
        generation={generation}
      >
        {row.granted_by.label === row.label ? "Source feat" : row.granted_by.label}
      </ReferenceHelpLink>
    </span>
  );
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
    return <ImportFields fields={details.fields} />;
  }
  if (!details.fields.length) {
    return (
      <>
        <p>These details appear in the previous import only.</p>
        <ImportFields fields={previous} />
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

function ImportFields({ fields }: { fields: ImportFieldView[] }) {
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
