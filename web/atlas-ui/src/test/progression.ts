import type {
  ProgressionSubjectRequest,
  ProgressionSubjectResponse,
} from "../generated/atlas";

export async function emptyPathContext({
  key,
  artifact_generation,
  read,
  visit_scope,
}: ProgressionSubjectRequest): Promise<ProgressionSubjectResponse> {
  if (read.kind !== "path_context" || read.edit)
    throw new Error("Unexpected progression read");
  return {
    key,
    artifact_generation,
    visit_scope,
    result: { kind: "path_context", context: { target: read.subject, visit_scope } },
  };
}
