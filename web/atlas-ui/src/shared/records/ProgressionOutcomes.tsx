import type { ReactNode } from "react";
import { InlineContext } from "../ui/actions/InlineAction";
import { ReadRecord } from "./ProgressionRelationship";
import type {
  ProgressionGrantView,
  ProgressionGraphLinkView as Link,
} from "../../generated/atlas";
import { BrowseSkillsLink, ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { presentation, grantHasOverview } from "./progressionSections";
import "./progressionOutcomes.css";

function destination(
  { neighbor, route }: Link,
  text = neighbor.label,
  accessibleLabel?: string | null,
) {
  return (
    <ProgressionSubjectLink
      key={route.id}
      subject={neighbor.subject}
      label={neighbor.label}
      accessibleLabel={accessibleLabel ?? neighbor.label}
    >
      {text}
    </ProgressionSubjectLink>
  );
}

// The graph has its own controls for concrete neighbors. It still shares the
// decision, schedule, conditions and directory action with the list.
export function ProgressionGrants({
  grants,
  links,
}: {
  grants: ProgressionGrantView[];
  links?: readonly Link[];
}) {
  const routes = new Map(links?.map((link) => [link.route.id, link]));
  const directory = grants.find((grant) => grant.browse_skills);
  const descriptions = links ? grants : grants.filter(grantHasOverview);
  return (
    <>
      {descriptions.length > 0 && (
        <ul className="progression-grants">
          {descriptions.map(
            ({ id, table, inheritance, summary, destinations, notes }) => (
              <li className="progression-grant" key={id}>
                {summary && <p>{summary}</p>}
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
                      label={inheritance.source.label}
                    >
                      {inheritance.source.label}
                    </ProgressionSubjectLink>
                  </p>
                )}
                {table && (
                  <div className="progression-grant__table">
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
                            {cells.map(
                              (
                                { text, feature, route_id, accessible_label },
                                column,
                              ) => {
                                const Cell = column === 0 ? "th" : "td";
                                const link = route_id && routes.get(route_id);
                                return (
                                  <Cell
                                    key={column}
                                    scope={column === 0 ? "row" : undefined}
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
                                      {link
                                        ? destination(link, text, accessible_label)
                                        : text}
                                    </InlineContext>
                                  </Cell>
                                );
                              },
                            )}
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
                {links && destinations.length > 0 && (
                  <div className="progression-grant__links">
                    {destinations.map((route) => {
                      const link = routes.get(route);
                      return link && destination(link);
                    })}
                  </div>
                )}
                {notes.map((note) => (
                  <p key={note}>{note}</p>
                ))}
                {directory?.id === id && <BrowseSkillsLink />}
              </li>
            ),
          )}
        </ul>
      )}
    </>
  );
}

export function ProgressionOutcomes<T extends Link>({
  links,
  grants,
  renderRow,
}: {
  links: T[];
  grants: ProgressionGrantView[];
  renderRow: (link: T) => ReactNode;
}) {
  const shown = new Set(grants.map(({ id }) => id));
  const simple = links.filter(
    ({ route }) =>
      !(
        route.kind === "effect" &&
        route.outcome.grant_id &&
        shown.has(route.outcome.grant_id)
      ),
  );
  const order = (link: T) => presentation(link.route)?.order ?? 0;
  // Preserve the server's destination order outside a schedule.
  const schedules = new Map<string, T[]>();
  for (const link of simple) {
    const view = presentation(link.route);
    if (view?.layout.kind !== "schedule") continue;
    const rows = schedules.get(view.group_id) ?? [];
    rows.push(link);
    schedules.set(view.group_id, rows);
  }
  for (const rows of schedules.values()) rows.sort((a, b) => order(b) - order(a));
  const ordered = simple.map((link) => {
    const view = presentation(link.route);
    return view?.layout.kind === "schedule"
      ? (schedules.get(view.group_id)?.pop() ?? link)
      : link;
  });
  return (
    <>
      {grants.length > 0 && <ProgressionGrants grants={grants} links={links} />}
      {simple.length > 0 && (
        <ul className="record-progression__relations">{ordered.map(renderRow)}</ul>
      )}
    </>
  );
}
