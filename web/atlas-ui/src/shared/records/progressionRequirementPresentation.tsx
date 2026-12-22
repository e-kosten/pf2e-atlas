import {
  requirementChildren,
  walkProgressionRequirements,
} from "./progressionRequirements";
import { recordNavigationIdentity } from "./recordNavigationIdentity";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { Fragment, type ReactNode } from "react";
import type { ProgressionRequirementView } from "../../generated/atlas";

export function flatPrerequisites(entries: ProgressionRequirementView[]) {
  const [first] = entries;
  if (entries.length !== 1) return;
  if (first.body.kind === "all_of") {
    if (first.body.children.every((entry) => requirementChildren(entry).length === 0))
      return first.body.children;
  } else if (requirementChildren(first).length === 0) {
    return entries;
  }
}

// Only equate mandatory leaves with an exact, addressable typed identity.
// In particular, a navigable record can carry a separate qualification.
function visibleFact(item: ProgressionRequirementView) {
  const { body, subject_key: key, navigation } = item;
  if (item.link_suffix) return;
  if (body.kind === "record") {
    if (body.qualification !== "plain" || navigation?.record_key !== body.record_key)
      return;
    return JSON.stringify([
      "record",
      recordNavigationIdentity(body.record_key, navigation),
      key,
    ]);
  }
  if (!key || navigation) return;
  switch (body.kind) {
    case "proficiency":
      return JSON.stringify([body.kind, key, body.minimum, body.subject]);
    case "attribute_minimum":
      return JSON.stringify([body.kind, key, body.attribute, body.minimum]);
    case "distinct_skills":
      return JSON.stringify([body.kind, key, body.minimums, body.skills]);
    case "class_is":
      return JSON.stringify([body.kind, key, body.class]);
  }
}

export function establishedFacts(
  inherited: ReadonlySet<string>,
  entries: ProgressionRequirementView[],
) {
  const facts = new Set(inherited);
  for (const item of flatPrerequisites(entries) ?? []) {
    const key = visibleFact(item);
    if (key) facts.add(key);
  }
  return facts;
}

export function nestedRequirements(
  entries: ProgressionRequirementView[],
  established: ReadonlySet<string>,
) {
  const simple = flatPrerequisites(entries);
  if (simple) {
    const remaining = simple.filter((item) => {
      const key = visibleFact(item);
      return !key || !established.has(key);
    });
    if (remaining.length !== simple.length)
      return { entries: remaining, additional: true };
  }
  return { entries, additional: false };
}

export function requirementPhrase(
  nodes: ProgressionRequirementView[],
  renderLeaf: (item: ProgressionRequirementView) => ReactNode,
  conjunction: "and" | "or" = "and",
): ReactNode {
  return nodes.map((item, index) => {
    // A summary cannot replace an addressable prerequisite in workspace prose.
    const members = requirementChildren(item);
    const children =
      item.label_is_summary &&
      !Array.from(walkProgressionRequirements(members)).some(
        (child) => child.subject_key || child.navigation,
      )
        ? []
        : members;
    // Keep nested alternatives and conjunctions readable as units inside another group.
    const grouped = nodes.length > 1 && children.length > 1;
    const last = index === nodes.length - 1;
    const comma = nodes.length > 2 || (grouped && conjunction === "and");
    const separator = last ? `${comma ? "," : ""} ${conjunction} ` : ", ";
    return (
      <Fragment key={item.path}>
        {index > 0 && separator}
        {children.length > 0 ? (
          <>
            {grouped && "("}
            {requirementPhrase(
              children,
              renderLeaf,
              item.body.kind === "any_of" ? "or" : "and",
            )}
            {grouped && ")"}
          </>
        ) : (
          renderLeaf(item)
        )}
      </Fragment>
    );
  });
}

/** Keep each leaf navigable. Only collapse a direct conjunction of
 * an attribute and a single group of skills at the same rank. */
export function attributeAndSkills(entries: ProgressionRequirementView[]) {
  const [root] = entries;
  if (
    entries.length !== 1 ||
    root.body.kind !== "all_of" ||
    root.body.children.length !== 2
  )
    return;
  const [attribute, group] = root.body.children;
  if (
    attribute.body.kind !== "attribute_minimum" ||
    !attribute.subject_key ||
    attribute.navigation ||
    (group.body.kind !== "all_of" && group.body.kind !== "any_of")
  )
    return;
  const [first, ...rest] = group.body.children;
  if (!rest.length || first.body.kind !== "proficiency") return;
  const rank = first.body;
  const skills = [];
  for (const item of group.body.children) {
    const { body } = item;
    if (
      body.kind !== "proficiency" ||
      body.subject.kind !== "skill" ||
      body.minimum !== rank.minimum ||
      item.navigation ||
      !item.subject_key ||
      item.link_suffix
    )
      return;
    skills.push(
      <ProgressionSubjectLink
        key={item.path}
        subject={{ kind: "requirement", key: item.subject_key }}
        label={item.label}
        accessibleLabel={item.label}
      >
        {body.subject.name}
      </ProgressionSubjectLink>,
    );
  }
  const word = group.body.kind === "any_of" ? "or" : "and";
  const links = skills.map((link, i) => (
    <Fragment key={link.key}>
      {i > 0 && (i === skills.length - 1 ? " " + word + " " : ", ")}
      {link}
    </Fragment>
  ));
  return { attribute, rank: rank.rank_label, links };
}
