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

export async function membershipContextPage(request: ProgressionSubjectRequest) {
  const view = await emptyPathContext(request);
  if (request.read.kind !== "path_context" || view.result.kind !== "path_context")
    throw new Error("Expected membership page");
  const offset = request.read.membership_offset ?? 0;
  const length = Math.min(12, 25 - offset);
  const context = view.result.context;
  context.membership_offset = request.read.membership_offset;
  context.next_membership_offset = offset + length < 25 ? offset + length : undefined;
  context.memberships = Array.from({ length }, (_, i) => {
    const n = i + offset + 1;
    return {
      role: "membership",
      witness: "witness:" + n,
      subject: { kind: "pool", key: "pool:" + n },
      title: "Collection " + n,
      visit_scope: "membership:" + n,
    };
  });
  return view;
}
