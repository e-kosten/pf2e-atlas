import {
  findPath,
  remove,
  type RuleGroupType,
  type RuleType,
} from "react-querybuilder";
import type { FilterEditorView, QueryPredicate } from "../../generated/atlas";
import { builderPredicate } from "./queryBuilder";

export function isAdditivePath(group: RuleGroupType, path: number[]): boolean {
  if (group.combinator !== "and" || group.not) return false;
  if (path.length <= 1) return true;
  const [index, ...rest] = path;
  const child = group.rules[index];
  return !!child && "rules" in child && isAdditivePath(child, rest);
}

function withFixed(
  filter: QueryPredicate | null,
  fixed?: QueryPredicate | null,
): QueryPredicate | null {
  return fixed && filter
    ? { kind: "all_of", children: [fixed, filter] }
    : (fixed ?? filter);
}

/** Only mandatory root terms can constrain an otherwise empty set of matches. */
function conjuncts(filter: QueryPredicate | null): QueryPredicate[] {
  if (!filter) return [];
  return filter.kind === "all_of" ? filter.children.flatMap(conjuncts) : [filter];
}
function positiveKind(term: QueryPredicate) {
  return (
    "field" in term &&
    term.field === "kind" &&
    (term.kind === "in" || (term.kind === "compare" && term.op === "eq"))
  );
}
function kindFallback(filter: QueryPredicate | null, fixed?: QueryPredicate | null) {
  const terms = conjuncts(filter);
  const kinds = terms.filter(
    (term) =>
      positiveKind(term) ||
      (term.kind === "not" && positiveKind(term.predicate)) ||
      (term.kind === "compare" && term.field === "kind" && term.op === "neq"),
  );
  if (
    kinds.length === terms.length ||
    !(kinds.some(positiveKind) || conjuncts(fixed ?? null).some(positiveKind))
  )
    return null;
  return withFixed(
    kinds.length > 1 ? { kind: "all_of", children: kinds } : (kinds[0] ?? null),
    fixed,
  );
}

/** Project the visible row as a unit. Removing by field or clause ID loses
 * duplicates, range bounds, and draft rows that have no committed clause yet. */
export function replacementContext(
  query: RuleGroupType,
  path: number[],
  rule: RuleType,
  editor: FilterEditorView,
  fixed?: QueryPredicate | null,
) {
  const target = findPath(path, query);
  if (
    !target ||
    "rules" in target ||
    target.field !== rule.field ||
    (target.id && target.id !== rule.id) ||
    !isAdditivePath(query, path)
  )
    return null;
  try {
    const remaining = builderPredicate(
      remove(query, path, { freeze: false }),
      editor.groups.flatMap((group) => group.fields.map((field) => field.definition)),
    );
    const filter = withFixed(remaining, fixed);
    return filter ? { filter, fallback: kindFallback(remaining, fixed) } : null;
  } catch {
    // Leave the full menu available to repair an unprojectable sibling.
    return null;
  }
}
