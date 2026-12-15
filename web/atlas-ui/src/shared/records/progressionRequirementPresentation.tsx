import {
  requirementChildren,
  walkProgressionRequirements,
} from "./progressionRequirements";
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
