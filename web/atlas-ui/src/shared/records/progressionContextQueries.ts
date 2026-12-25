import { infiniteQueryOptions, queryOptions } from "@tanstack/react-query";
import type { ProgressionTarget } from "../../app/progressionLocation";
import type {
  ProgressionInputView,
  ProgressionPathContextView,
  ProgressionSubject,
  ProgressionSubjectRead,
} from "../../generated/atlas";
import { boundReferenceMeta } from "../queries/referenceQueries";
import { invalidProgressionResponse, readSubject } from "./recordExploreQueries";

export type PathEdit = NonNullable<
  Extract<ProgressionSubjectRead, { kind: "path_context" }>["edit"]
>;

export function targetKey(target: ProgressionSubject) {
  return target.kind === "record" ? target.record_key : target.key;
}

export function sameTarget(a: ProgressionTarget, b: ProgressionTarget) {
  return (
    a.kind === b.kind &&
    targetKey(a) === targetKey(b) &&
    a.visit_scope === b.visit_scope
  );
}

// A spell list uses one requirement address for its grants and its members.
// Only merge the two presentations for the exact visit the service identifies.
export function isCollection(
  target: ProgressionTarget | undefined,
  context?: ProgressionPathContextView,
) {
  return (
    target?.kind === "pool" ||
    (target?.kind === "requirement" &&
      !!context?.pools?.some(
        (link) =>
          link.role === "pool" &&
          sameTarget(target, { ...link.subject, visit_scope: link.visit_scope }),
      ))
  );
}

// The subject itself has no binding. The outer response echoes the input
// scope even for an edit that replaces it with a different one.
function subjectOf(target: ProgressionTarget): ProgressionSubject {
  return target.kind === "record"
    ? { kind: "record", record_key: target.record_key }
    : { kind: target.kind, key: target.key };
}

export function progressionContextQuery(
  target: ProgressionTarget,
  generation: string,
  edit?: PathEdit,
) {
  return pathRead(target, generation, edit ? { edit } : {});
}

export function membershipPageQuery(
  target: ProgressionTarget,
  generation: string,
  offset: number,
) {
  return pathRead(target, generation, { membership_offset: offset });
}

function pathRead(
  target: ProgressionTarget,
  generation: string,
  request:
    | { edit?: PathEdit; membership_offset?: never }
    | { membership_offset: number; edit?: never },
) {
  const offset = request.membership_offset ?? 0;
  return queryOptions({
    queryKey: ["progression-path", generation, target, request],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      const { result } = await readSubject(
        targetKey(target),
        generation,
        { kind: "path_context", subject: subjectOf(target), ...request },
        signal,
        { scope: target.visit_scope },
      );
      if (result.kind !== "path_context") throw invalidProgressionResponse();
      const context = result.context;
      const next = context.next_membership_offset;
      const count = context.memberships?.length ?? 0;
      // Edits replace the binding only. A different subject is a separate,
      // explicit recovery link and can never be the result of an answer.
      if (
        context.target.kind !== target.kind ||
        !targetKey(context.target) ||
        targetKey(context.target) !== targetKey(target) ||
        (!request.edit && context.visit_scope !== target.visit_scope) ||
        (context.membership_offset ?? 0) !== offset ||
        (offset > 0 && !count) ||
        (next != null && (!count || next !== offset + count))
      )
        throw invalidProgressionResponse();
      return context;
    },
  });
}

// List and Graph reuse the same validated continuation reads. The existing
// bounded List queue controls when to request the next page on active tabs.
export function membershipPagesQuery(
  first: ProgressionPathContextView,
  generation: string,
) {
  const target = { ...first.target, visit_scope: first.visit_scope };
  return infiniteQueryOptions({
    queryKey: ["progression-memberships", generation, target],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    initialPageParam: 0,
    initialData: { pages: [first], pageParams: [0] },
    queryFn: ({ client, pageParam }) =>
      pageParam
        ? client.fetchQuery(membershipPageQuery(target, generation, pageParam))
        : first,
    getNextPageParam: (page) => page.next_membership_offset,
  });
}

export function inputOptionsQuery(
  target: ProgressionTarget,
  generation: string,
  input: ProgressionInputView,
  search: string,
) {
  const query = search.trim();
  return infiniteQueryOptions({
    queryKey: ["progression-path-input", generation, target, input.key, query],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    initialPageParam: 0,
    queryFn: async ({ signal, pageParam: offset }) => {
      if (!query && !offset)
        return { options: input.options, next_offset: input.next_offset };
      const { result } = await readSubject(
        targetKey(target),
        generation,
        {
          kind: "input_options",
          subject: subjectOf(target),
          input: input.key,
          query,
          offset,
        },
        signal,
        { scope: target.visit_scope },
      );
      if (
        result.kind !== "input_options" ||
        result.input !== input.key ||
        result.query !== query ||
        result.offset !== offset ||
        (result.next_offset != null &&
          (!result.options.length ||
            result.next_offset !== offset + result.options.length))
      )
        throw invalidProgressionResponse();
      return result;
    },
    getNextPageParam: (page) => page.next_offset ?? undefined,
  });
}
