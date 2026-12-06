import { Fragment, type ReactNode } from "react";
import type { ProgressionRequirementView } from "../../generated/atlas";

export function flatPrerequisites(entries: ProgressionRequirementView[]) {
  const [first] = entries;
  if (entries.length !== 1) return;
  if (first.kind === "all_of") {
    if (first.children.every(({ children }) => children.length === 0))
      return first.children;
  } else if (first.children.length === 0) {
    return entries;
  }
}

export function requirementPhrase(
  nodes: ProgressionRequirementView[],
  renderLeaf: (item: ProgressionRequirementView) => ReactNode,
  conjunction: "and" | "or" = "and",
): ReactNode {
  return nodes.map((item, index) => {
    const { children } = item;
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
              item.kind === "any_of" ? "or" : "and",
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
