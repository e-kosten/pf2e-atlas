import { useContext, type ReactNode } from "react";
import { ClassBrowseLink } from "./ReferenceProfiles";
import { comparesOptions } from "./progressionRoute";
import { ListLinks, Qualifications } from "./ProgressionListLinks";
import { InlineContext } from "../ui/actions/InlineAction";
import {
  ProgressionDisclosure,
  ReadRecord,
  ProgressionRelationshipIdentity,
} from "./ProgressionRelationship";
import type {
  ProgressionSubjectView,
  ProgressionGrantView,
  ProgressionGraphLinkView as Link,
  ProficiencyRank,
  OutcomeTiming,
  ProficiencySubject,
} from "../../generated/atlas";
import {
  BrowseSkillsLink,
  ProgressionActivation,
  ProgressionSubjectLink,
} from "./ProgressionSubjectLink";
import { presentation, grantHasOverview } from "./progressionSections";
import { ContributionRows, type ContributionOrigin } from "./ProgressionContributions";
import "./progressionOutcomes.css";

export function SpellListBrowse({
  action,
  children,
}: {
  children?: React.ReactNode;
  action: ProgressionSubjectView["spell_search"];
}) {
  const activation = useContext(ProgressionActivation);
  return (
    action && (
      <ClassBrowseLink predicate={action.predicate} onBrowse={activation?.browse}>
        {children ?? action.label}
      </ClassBrowseLink>
    )
  );
}

// The same editable Search action as the class reader. Keep the source
// next to the pool, including when there are no named spell destinations.
export function SpellPoolLink({ route }: { route: Link["route"] }) {
  if (route.kind !== "effect" || !route.outcome.spell_search) return null;
  return (
    <div className="record-progression__meta">
      <InlineContext
        actions={
          route.evidence && (
            <ReadRecord navigation={route.evidence} label="Read cantrip rule" />
          )
        }
      >
        <SpellListBrowse action={route.outcome.spell_search} />
      </InlineContext>
    </div>
  );
}

function destination(
  { neighbor, route }: Link,
  text = neighbor.label,
  accessibleLabel?: string | null,
) {
  return (
    <ProgressionSubjectLink
      key={route.id}
      subject={neighbor.subject}
      visitScope={neighbor.visit_scope}
      label={neighbor.label}
      accessibleLabel={accessibleLabel ?? neighbor.label}
    >
      {text}
    </ProgressionSubjectLink>
  );
}

export function isAcquisitionRank(timing: OutcomeTiming, level: number | null) {
  return (
    timing.trigger === "acquisition" &&
    (timing.earliest_level ?? 1) <= 1 &&
    (level ?? 1) <= 1
  );
}

// Ranger lists Nature at class entry. The Vindicator exclusion makes the
// projected timing unknown, even though the class rules date the base rank.
export function isExcludedStartingSkill(grant: ProgressionGrantView) {
  const [step] = grant.grant.steps;
  const [effect] = step?.effects ?? [];
  const condition = step?.condition;
  return (
    grant.grant.steps.length === 1 &&
    step.effects.length === 1 &&
    condition?.kind === "not" &&
    condition.value.kind === "test" &&
    condition.value.value.kind === "option" &&
    condition.value.value.family === "feature" &&
    condition.value.value.value === "vindicator" &&
    step.timing.trigger === "unknown" &&
    step.timing.earliest_level == null &&
    effect?.kind === "proficiency" &&
    effect.value.subject.kind === "skill" &&
    effect.value.subject.name === "Nature" &&
    effect.value.change === "grant_minimum" &&
    effect.value.selection === "automatic" &&
    effect.value.lifetime.kind === "permanent" &&
    effect.value.level == null &&
    grant.destinations.length === 1 &&
    grant.notes.length > 0 &&
    !grant.inheritance &&
    !grant.table
  );
}

type ProficiencyDestination = { link: Link; name: string };
type StartingChecks = { checks: (ProficiencyDestination & { rankLabel: string })[] };
type ProficiencyRankRow = {
  label: string;
  destinations: ProficiencyDestination[];
};
type ProficiencyGroup = {
  family: string;
  ranks: Map<ProficiencyRank, ProficiencyRankRow>;
  qualified: ProgressionGrantView[];
};

function proficiencyFamily(subject: ProficiencySubject) {
  switch (subject.kind) {
    case "perception":
    case "saving_throw":
      return "checks";
    case "class_category":
      return ["simple", "martial", "advanced", "unarmed"].includes(subject.category)
        ? "Weapons"
        : "Defenses";
    case "martial_firearms":
      return "Weapons";
    case "skill":
    case "lore":
      return "Skills";
    case "spellcasting":
      return "Spellcasting";
    case "class_dc":
      return "Class DCs";
    default:
      return undefined;
  }
}

function compactProficiency(
  grant: ProgressionGrantView,
  routes: ReadonlyMap<string, Link>,
) {
  const [id] = grant.destinations;
  const link = routes.get(id);
  if (
    !link ||
    grant.heading.kind !== "proficiencies" ||
    grant.destinations.length !== 1 ||
    grant.table ||
    grant.inheritance ||
    grant.summary ||
    grant.notes.length ||
    grant.browse_skills
  )
    return;

  const { neighbor, route } = link;
  const fact = neighbor.fact;
  if (
    route.kind !== "effect" ||
    fact?.kind !== "proficiency" ||
    neighbor.level != null ||
    neighbor.navigation ||
    neighbor.qualifications?.length ||
    neighbor.facts?.length ||
    route.level != null ||
    route.notes?.length
  )
    return;

  const { condition, effect, selection, timing, presentation } = route.outcome;
  if (
    effect.kind !== "proficiency" ||
    condition ||
    selection !== "fixed" ||
    timing.trigger !== "acquisition" ||
    timing.earliest_level != null ||
    presentation.layout.kind !== "single"
  )
    return;

  const { change, level, eligibility, lifetime, restrictions } = effect.value;
  if (
    change !== "grant_minimum" ||
    level != null ||
    eligibility ||
    lifetime.kind !== "permanent" ||
    restrictions?.length
  )
    return;

  const family = proficiencyFamily(fact.subject);
  const prefix = fact.rank_label + " in ";
  if (!family || !neighbor.label.startsWith(prefix)) return;

  // Rank and family come from typed facts. Shorten the supplied label for display.
  const subjectLabel = neighbor.label.slice(prefix.length);
  const name =
    fact.subject.kind === "saving_throw"
      ? subjectLabel.replace(/ saves$/, "")
      : subjectLabel.charAt(0).toLocaleUpperCase() + subjectLabel.slice(1);
  if (!name) return;

  return {
    family,
    rank: fact.minimum,
    rankLabel: fact.rank_label,
    destination: { link, name },
  };
}

function grantRows(
  grants: ProgressionGrantView[],
  routes: ReadonlyMap<string, Link>,
  starting: boolean,
) {
  const byFamily = new Map<string, ProficiencyGroup>();
  const rows: (ProgressionGrantView | ProficiencyGroup | StartingChecks)[] = [];
  const checks: StartingChecks["checks"] = [];
  const qualified: ProgressionGrantView[] = [];
  for (const grant of grants) {
    const compact = compactProficiency(grant, routes);
    if (!compact) {
      if (starting && isExcludedStartingSkill(grant)) qualified.push(grant);
      else rows.push(grant);
      continue;
    }
    if (compact.family === "checks") {
      checks.push({ ...compact.destination, rankLabel: compact.rankLabel });
      continue;
    }
    let group = byFamily.get(compact.family);
    if (!group) {
      group = { family: compact.family, ranks: new Map(), qualified: [] };
      byFamily.set(compact.family, group);
      rows.push(group);
    }
    const rank = group.ranks.get(compact.rank);
    if (rank) rank.destinations.push(compact.destination);
    else {
      group.ranks.set(compact.rank, {
        label: compact.rankLabel,
        destinations: [compact.destination],
      });
    }
  }
  if (qualified.length) {
    const skills = byFamily.get("Skills");
    if (skills) skills.qualified = qualified;
    else rows.push({ family: "Skills", ranks: new Map(), qualified });
  }
  return checks.length ? [{ checks }, ...rows] : rows;
}

function StartingCheckRow({ checks }: StartingChecks) {
  return (
    <li className="progression-grant">
      <ProgressionRelationshipIdentity
        title={
          <div className="progression-grant__pairs">
            {checks.map(({ link, name, rankLabel }) => (
              <span className="progression-grant__pair" key={link.route.id}>
                {destination(link, name)}
                <span className="progression-grant__rank-label">{rankLabel}</span>
              </span>
            ))}
          </div>
        }
      />
    </li>
  );
}

function ProficiencyGrantGroup({
  family,
  ranks,
  qualified,
  renderGrant,
}: ProficiencyGroup & { renderGrant: (grant: ProgressionGrantView) => ReactNode }) {
  const [firstRank] = ranks.values();
  const [first] = firstRank?.destinations ?? [];
  const single =
    family === "Spellcasting" &&
    ranks.size === 1 &&
    firstRank?.destinations.length === 1;
  return (
    <li className="progression-grant">
      <ProgressionRelationshipIdentity
        title={
          <div className="progression-grant__family" data-single={single || undefined}>
            <div>{single ? destination(first.link, first.name) : family}</div>
            {single ? (
              <span className="progression-grant__rank-label">{firstRank.label}</span>
            ) : (
              <div>
                {[...ranks].map(([rank, { label, destinations }]) => (
                  <div className="progression-grant__rank" key={rank}>
                    <span className="progression-grant__rank-label">{label}</span>
                    <div className="progression-grant__destinations">
                      {destinations.map(({ link, name }) => (
                        <span key={link.route.id}>{destination(link, name)}</span>
                      ))}
                    </div>
                  </div>
                ))}
                {qualified.length > 0 && (
                  <ul className="progression-grants progression-grant__qualified">
                    {qualified.map(renderGrant)}
                  </ul>
                )}
              </div>
            )}
          </div>
        }
      />
    </li>
  );
}

function inlineRankSchedule(
  { inheritance, table, summary }: ProgressionGrantView,
  routes: ReadonlyMap<string, Link>,
) {
  if (
    !inheritance?.subject ||
    !table ||
    table.columns.length !== 2 ||
    table.rows.length !== 2
  )
    return;

  const ranks = [];
  for (const { cells } of table.rows) {
    const [levels, rank] = cells;
    if (
      cells.length !== 2 ||
      levels.feature ||
      levels.route_id ||
      levels.accessible_label ||
      !rank.route_id ||
      rank.feature
    )
      return;

    const link = routes.get(rank.route_id);
    const range = /^(\d+)(–\d+|\+)$/.exec(levels.text);
    if (!link || !range) return;
    ranks.push({ link, rank, start: range[1], levels: levels.text });
  }

  const synopsis = ranks.map(({ rank, start }) => rank.text + " from level " + start);
  if (summary && summary !== synopsis.join(" · ")) return;
  return ranks;
}

export type ScheduleState = {
  isOpen: (id: string) => boolean;
  setOpen: (id: string, open: boolean) => void;
};

// The graph has its own controls for concrete neighbors. It still shares the
// decision, schedule, conditions and directory action with the list.
export function ProgressionGrants({
  grants,
  links,
  schedules,
  starting = false,
}: {
  starting?: boolean;
  grants: ProgressionGrantView[];
  schedules: ScheduleState;
  links?: readonly Link[];
}) {
  const routes = new Map(links?.map((link) => [link.route.id, link]));
  const directory = grants.find((grant) => grant.browse_skills);
  const descriptions = links ? grants : grants.filter(grantHasOverview);
  function renderGrant(grant: ProgressionGrantView) {
    const { id, table, inheritance, summary, destinations, notes } = grant;
    const inline = links && inlineRankSchedule(grant, routes);
    return (
      <li className="progression-grant" key={id}>
        {inheritance && (
          <p>
            {inheritance.subject && (
              <>
                <strong>{inheritance.subject}</strong> ·{" "}
              </>
            )}
            Through{" "}
            <ProgressionSubjectLink
              subject={inheritance.source.subject}
              visitScope={inheritance.source.visit_scope}
              label={inheritance.source.label}
            >
              {inheritance.source.label}
            </ProgressionSubjectLink>
          </p>
        )}
        {inline ? (
          <div className="progression-grant__pairs">
            {inline.map(({ link, rank, levels }) => (
              <span className="progression-grant__pair" key={link.route.id}>
                {destination(link, rank.text, rank.accessible_label)}
                <span className="progression-grant__rank-label">
                  {levels.includes("–") ? "Levels " : "Level "}
                  {levels}
                </span>
              </span>
            ))}
          </div>
        ) : (
          summary && <p>{summary}</p>
        )}
        {table && !inline && (
          <GrantTable
            table={table}
            routes={routes}
            disclosure={inheritance && summary ? id : undefined}
            schedules={schedules}
          />
        )}
        {links && destinations.length > 0 && (
          <div className="progression-grant__links">
            {destinations.map((route) => {
              const link = routes.get(route);
              return (
                link && (
                  <ProgressionRelationshipIdentity
                    key={route}
                    title={destination(link)}
                    optionCount={
                      comparesOptions(link.route)
                        ? link.neighbor.option_count
                        : undefined
                    }
                    actions={
                      link.neighbor.navigation && (
                        <ReadRecord
                          navigation={link.neighbor.navigation}
                          label={"Read " + link.neighbor.label}
                        />
                      )
                    }
                  >
                    <Qualifications notes={link.neighbor.qualifications} />
                    <ListLinks links={link.neighbor.facts} />
                  </ProgressionRelationshipIdentity>
                )
              );
            })}
          </div>
        )}
        {notes.map((note) => (
          <p key={note}>{note}</p>
        ))}
        {directory?.id === id && <BrowseSkillsLink />}
      </li>
    );
  }

  return descriptions.length > 0 ? (
    <ul className="progression-grants">
      {grantRows(descriptions, routes, starting).map((row) => {
        if ("checks" in row) {
          return <StartingCheckRow key="checks" checks={row.checks} />;
        }
        if ("family" in row) {
          return (
            <ProficiencyGrantGroup
              key={row.family}
              {...row}
              renderGrant={renderGrant}
            />
          );
        }
        return renderGrant(row);
      })}
    </ul>
  ) : null;
}

export function GrantTable({
  table,
  routes,
  disclosure,
  schedules,
  scrollable,
}: {
  scrollable?: boolean;
  table: NonNullable<ProgressionGrantView["table"]>;
  routes: ReadonlyMap<string, Link>;
  disclosure?: string;
  schedules: ScheduleState;
}) {
  const content = (
    <div
      className="progression-grant__table"
      role={scrollable ? "region" : undefined}
      aria-label={scrollable ? table.label : undefined}
      tabIndex={scrollable ? 0 : undefined}
    >
      <table className="progression-comparison" aria-label={table.label}>
        <thead>
          <tr>
            {table.columns.map((title, index) => (
              <th key={index} scope="col">
                {title}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {table.rows.map(({ cells }, index) => (
            <tr key={index}>
              {cells.map(({ text, feature, route_id, accessible_label }, column) => {
                const Cell = column === 0 ? "th" : "td";
                const link = route_id && routes.get(route_id);
                return (
                  <Cell
                    key={column}
                    scope={column === 0 ? "row" : undefined}
                    aria-label={!feature && !link ? accessible_label : undefined}
                  >
                    <InlineContext
                      actions={
                        feature && (
                          <ReadRecord
                            navigation={feature}
                            label={"Read " + (accessible_label ?? text)}
                          />
                        )
                      }
                    >
                      {link ? destination(link, text, accessible_label) : text}
                    </InlineContext>
                  </Cell>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
  if (!disclosure) return content;
  // For a comparison the column headings name the alternatives. Keep
  // those visible even when the individual rank rows are collapsed.
  const caption =
    table.columns.length > 2
      ? [table.label, ...table.columns.slice(1)].join(" · ")
      : table.label;
  const key = JSON.stringify(["schedule", disclosure]);
  return (
    <ProgressionDisclosure
      label={caption}
      open={schedules.isOpen(key)}
      onOpenChange={(open) => schedules.setOpen(key, open)}
    >
      {content}
    </ProgressionDisclosure>
  );
}

export function ProgressionOutcomes<T extends Link>({
  links,
  grants,
  renderRow,
  schedules,
  origin,
  qualification,
  partial,
  starting,
}: {
  partial?: boolean;
  starting?: boolean;
  schedules: ScheduleState;
  qualification?: (link: Link) => ReactNode;
  links: T[];
  grants: ProgressionGrantView[];
  renderRow: (link: T) => ReactNode;
  origin: ContributionOrigin;
}) {
  const contextual = links.filter((link) => link.contribution);
  const ordinary = links.filter((link) => !link.contribution);
  const displayed = grants.filter(
    ({ id, destinations, table }) =>
      table ||
      !contextual.some(
        ({ contribution, route }) =>
          contribution?.decision_id === id && destinations.includes(route.id),
      ),
  );
  const shown = new Set(displayed.map(({ id }) => id));
  const simple = ordinary.filter(
    ({ route }) =>
      !(
        route.kind === "effect" &&
        route.outcome.grant_id &&
        shown.has(route.outcome.grant_id)
      ),
  );
  const order = (link: T) => presentation(link.route)?.order ?? 0;
  // Preserve the server's destination order outside a schedule.
  const orderedGroups = new Map<string, T[]>();
  for (const link of simple) {
    const view = presentation(link.route);
    if (view?.layout.kind !== "schedule") continue;
    const rows = orderedGroups.get(view.group_id) ?? [];
    rows.push(link);
    orderedGroups.set(view.group_id, rows);
  }
  for (const rows of orderedGroups.values()) rows.sort((a, b) => order(b) - order(a));
  const ordered = simple.map((link) => {
    const view = presentation(link.route);
    return view?.layout.kind === "schedule"
      ? (orderedGroups.get(view.group_id)?.pop() ?? link)
      : link;
  });
  return (
    <>
      <ContributionRows
        links={contextual}
        partial={partial}
        origin={origin}
        qualification={qualification}
      />
      {displayed.length > 0 && (
        <ProgressionGrants
          grants={displayed}
          links={ordinary}
          schedules={schedules}
          starting={starting}
        />
      )}
      {simple.length > 0 && (
        <ul className="record-progression__relations">{ordered.map(renderRow)}</ul>
      )}
    </>
  );
}
