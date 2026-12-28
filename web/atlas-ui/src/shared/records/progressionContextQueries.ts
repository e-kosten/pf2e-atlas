import { queryOptions } from "@tanstack/react-query";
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
    ((target?.kind === "requirement" || target?.kind === "choice") &&
      !!context?.collection &&
      sameTarget(target, { ...context.target, visit_scope: context.visit_scope }))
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
  const request = edit ? { edit } : {};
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
      // Edits replace the binding only. A different subject is a separate,
      // explicit recovery link and can never be the result of an answer.
      if (
        context.target.kind !== target.kind ||
        !targetKey(context.target) ||
        targetKey(context.target) !== targetKey(target) ||
        (!edit && context.visit_scope !== target.visit_scope) ||
        (edit?.input === "level" &&
          !context.recovery &&
          context.level !== (edit.operation === "clear" ? undefined : edit.value))
      )
        throw invalidProgressionResponse();
      return context;
    },
  });
}

export function inputOptionsQuery(
  target: ProgressionTarget,
  generation: string,
  input: ProgressionInputView,
  search: string,
  offset: number,
) {
  const query = search.trim();
  return queryOptions({
    queryKey: ["progression-path-input", generation, target, input.key, query, offset],
    meta: boundReferenceMeta(generation),
    staleTime: Infinity,
    retry: false,
    queryFn: async ({ signal }) => {
      if (!query && !offset)
        return {
          offset,
          options: input.options,
          total: input.total,
          next_offset: input.next_offset,
        };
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
        result.total < offset + result.options.length ||
        (result.next_offset != null) !==
          result.total > offset + result.options.length ||
        (result.next_offset != null &&
          (!result.options.length ||
            result.next_offset !== offset + result.options.length))
      )
        throw invalidProgressionResponse();
      return result;
    },
  });
}
