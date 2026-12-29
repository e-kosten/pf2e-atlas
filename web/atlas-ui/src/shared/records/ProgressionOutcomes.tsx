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
}: {
  action: ProgressionSubjectView["spell_search"];
}) {
  const activation = useContext(ProgressionActivation);
  return (
    action && (
      <ClassBrowseLink predicate={action.predicate} onBrowse={activation?.browse}>
        {action.label}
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

type SkillDestination = { link: Link; name: string };
type SkillRankRow = {
  id: string;
  label: string;
  skills: SkillDestination[];
};

function compactSkill(grant: ProgressionGrantView, routes: ReadonlyMap<string, Link>) {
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
    (fact.subject.kind !== "skill" && fact.subject.kind !== "lore") ||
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

  return {
    rank: fact.minimum,
    label: fact.rank_label,
    skill: { link, name: fact.subject.name },
  };
}

function grantRows(grants: ProgressionGrantView[], routes: ReadonlyMap<string, Link>) {
  const byRank = new Map<ProficiencyRank, SkillRankRow>();
  const rows: (ProgressionGrantView | SkillRankRow)[] = [];
  for (const grant of grants) {
    const compact = compactSkill(grant, routes);
    if (!compact) {
      rows.push(grant);
      continue;
    }
    const existing = byRank.get(compact.rank);
    if (existing) {
      existing.skills.push(compact.skill);
    } else {
      const row = { id: grant.id, label: compact.label, skills: [compact.skill] };
      byRank.set(compact.rank, row);
      rows.push(row);
    }
  }
  return rows;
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
}: {
  grants: ProgressionGrantView[];
  schedules: ScheduleState;
  links?: readonly Link[];
}) {
  const routes = new Map(links?.map((link) => [link.route.id, link]));
  const directory = grants.find((grant) => grant.browse_skills);
  const descriptions = links ? grants : grants.filter(grantHasOverview);
  return (
    <>
      {descriptions.length > 0 && (
        <ul className="progression-grants">
          {grantRows(descriptions, routes).map((row) => {
            if ("skills" in row) {
              const grouped = row.skills.length > 1;
              return (
                <li className="progression-grant" key={row.id}>
                  <ProgressionRelationshipIdentity
                    title={
                      <div className="progression-grant__rank">
                        {grouped && <strong>{row.label}</strong>}
                        <div className="progression-grant__skills">
                          {row.skills.map(({ link, name }) => (
                            <span key={link.route.id}>
                              {destination(link, grouped ? name : link.neighbor.label)}
                            </span>
                          ))}
                        </div>
                      </div>
                    }
                  />
                </li>
              );
            }

            const { id, table, inheritance, summary, destinations, notes } = row;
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
                {summary && <p>{summary}</p>}
                {table && (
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
          })}
        </ul>
      )}
    </>
  );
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
}: {
  partial?: boolean;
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
        <ProgressionGrants grants={displayed} links={ordinary} schedules={schedules} />
      )}
      {simple.length > 0 && (
        <ul className="record-progression__relations">{ordered.map(renderRow)}</ul>
      )}
    </>
  );
}
