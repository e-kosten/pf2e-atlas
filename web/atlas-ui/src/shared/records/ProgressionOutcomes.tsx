import type { ReactNode } from "react";
import { ReadRecord } from "./ProgressionRelationship";
import type {
  ProgressionSkillScheduleView,
  ProgressionGraphLinkView as Link,
} from "../../generated/atlas";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { presentation } from "./progressionSections";
import "./progressionOutcomes.css";

function destination(
  { neighbor, route }: Link,
  text = neighbor.label,
  qualifier?: string,
) {
  return (
    <ProgressionSubjectLink
      key={route.id}
      subject={neighbor.subject}
      label={neighbor.label}
      accessibleLabel={
        qualifier ? neighbor.label + " (" + qualifier + ")" : neighbor.label
      }
    >
      {text}
    </ProgressionSubjectLink>
  );
}

function Comparison({ links }: { links: Link[] }) {
  const rows = new Map<string, ReactNode[]>();
  for (const link of links) {
    const layout = presentation(link.route)?.layout;
    if (layout?.kind !== "comparison") continue;
    const cells = rows.get(layout.skill) ?? [];
    cells[layout.if_trained ? 1 : 0] = destination(link, layout.rank);
    rows.set(layout.skill, cells);
  }
  return (
    <table className="progression-comparison">
      <caption>Choose one skill</caption>
      <thead>
        <tr>
          <th scope="col">Skill</th>
          <th scope="col">If untrained</th>
          <th scope="col">If trained</th>
        </tr>
      </thead>
      <tbody>
        {Array.from(rows, ([name, cells]) => (
          <tr key={name}>
            <th scope="row">{name}</th>
            <td>{cells[0]}</td>
            <td>{cells[1]}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

type Expansion = {
  expandedBranches: readonly string[];
  setBranchExpanded: (key: string, open: boolean) => void;
};
// Commit the branch with the activating click. A deferred toggle event can
// otherwise cancel a link activated immediately after opening the disclosure.
function SkillDisclosure({
  branch,
  label,
  expansion,
  children,
}: {
  branch: string;
  label: string;
  expansion: Expansion;
  children: ReactNode;
}) {
  const open = expansion.expandedBranches.includes(branch);
  return (
    <details open={open}>
      <summary
        onClick={(event) => {
          event.preventDefault();
          expansion.setBranchExpanded(branch, !open);
        }}
      >
        {label}
      </summary>
      {children}
    </details>
  );
}

function SkillSchedule({ schedule }: { schedule: ProgressionSkillScheduleView }) {
  return (
    <>
      <table
        className="progression-comparison progression-schedule"
        aria-label="Temporary skill ranks"
      >
        <thead>
          <tr>
            <th scope="col">Tome</th>
            <th scope="col">One skill</th>
            <th scope="col">Other skill</th>
          </tr>
        </thead>
        <tbody>
          {schedule.steps.map((step) => (
            <tr key={step.when}>
              <th scope="row">
                {step.when}
                {step.feature && (
                  <ReadRecord
                    navigation={step.feature}
                    label={"Read " + step.when + " Benefit (Tome)"}
                  />
                )}
              </th>
              <td>{step.first}</td>
              <td>{step.second}</td>
            </tr>
          ))}
        </tbody>
      </table>
      <p>{schedule.upgrades}</p>
    </>
  );
}

// The schedule already explains each pick. Link each distinct destination
// once, even when both picks reach it at different stages.
function skillRankIndex(links: Link[]) {
  const skills = new Map<string, Map<string, ReactNode>>();
  for (const link of links) {
    const { subject, fact } = link.neighbor;
    if (
      subject.kind !== "requirement" ||
      fact?.kind !== "proficiency" ||
      fact.subject.kind !== "skill"
    )
      return null;
    const ranks = skills.get(fact.subject.name) ?? new Map<string, ReactNode>();
    if (!ranks.has(subject.key))
      ranks.set(subject.key, destination(link, fact.rank_label));
    skills.set(fact.subject.name, ranks);
  }
  return (
    <ul className="progression-skill-index">
      {Array.from(skills)
        .sort(([a], [b]) => a.localeCompare(b))
        .map(([name, ranks]) => (
          <li key={name}>
            <span>{name}</span>
            <div>{Array.from(ranks.values())}</div>
          </li>
        ))}
    </ul>
  );
}

function SkillChoices({
  links,
  expansion,
  schedule,
}: {
  links: Link[];
  expansion: Expansion;
  schedule?: ProgressionSkillScheduleView;
}) {
  const summary = presentation(links[0].route)?.summary;
  const index = schedule && skillRankIndex(links);
  if (schedule && index) {
    return (
      <div className="progression-skill-choices">
        {summary && <p>{summary}</p>}
        <SkillSchedule schedule={schedule} />
        <SkillDisclosure
          branch={schedule.group_id}
          label="Skill progression"
          expansion={expansion}
        >
          {index}
        </SkillDisclosure>
      </div>
    );
  }

  const stages = new Map<number, Link[]>();
  for (const link of links) {
    const view = presentation(link.route)!;
    const entries = stages.get(view.order) ?? [];
    entries.push(link);
    stages.set(view.order, entries);
  }
  const choices = Array.from(stages, ([order, rows]) => {
    const layout = presentation(rows[0].route)?.layout;
    if (layout?.kind !== "skills") return null;
    const key = presentation(rows[0].route)!.group_id + ":" + order;
    return (
      <SkillDisclosure
        key={order}
        branch={key}
        label={layout.stage}
        expansion={expansion}
      >
        <ul>
          {rows.map((link) => (
            <li key={link.route.id}>
              {destination(
                link,
                link.neighbor.label,
                stages.size > 1 || !summary ? layout.stage : undefined,
              )}
            </li>
          ))}
        </ul>
      </SkillDisclosure>
    );
  });
  return (
    <div className="progression-skill-choices">
      {summary && <p>{summary}</p>}
      {choices}
    </div>
  );
}

export function ProgressionOutcomes<T extends Link>({
  links,
  schedule,
  renderRow,
  expansion,
}: {
  expansion: Expansion;
  links: T[];
  schedule?: ProgressionSkillScheduleView;
  renderRow: (link: T) => ReactNode;
}) {
  const simple: T[] = [];
  const groups = new Map<string, T[]>();
  for (const link of links) {
    const view = presentation(link.route);
    if (!view || !["comparison", "skills"].includes(view.layout.kind)) {
      simple.push(link);
      continue;
    }
    const rows = groups.get(view.group_id) ?? [];
    rows.push(link);
    groups.set(view.group_id, rows);
  }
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
      {simple.length > 0 && (
        <ul className="record-progression__relations">{ordered.map(renderRow)}</ul>
      )}
      {Array.from(groups, ([id, rows]) => {
        rows.sort((a, b) => order(a) - order(b));
        return presentation(rows[0].route)?.layout.kind === "comparison" ? (
          <Comparison key={id} links={rows} />
        ) : (
          <SkillChoices
            key={id}
            links={rows}
            expansion={expansion}
            schedule={id === schedule?.group_id ? schedule : undefined}
          />
        );
      })}
    </>
  );
}
