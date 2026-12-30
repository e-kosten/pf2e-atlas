import type { QueryClient } from "@tanstack/react-query";
import { getProgressionDirections } from "../../api/atlasApi";
import type {
  ProgressionDirectionGraph,
  ProgressionEntryView,
  ProgressionRequirementView,
  ProgressionDirectionVisit,
  ProgressionDirectionRequest,
} from "../../generated/atlas";
import type { ProgressionTarget } from "../../app/progressionLocation";
import { boundReferenceMeta } from "../queries/referenceQueries";
import type { GraphBranchPage, GraphDirection } from "./progressionGraphModel";
import { requirementChildren } from "./progressionRequirements";
import type { BranchRead } from "./progressionBranchScan";
import {
  changedGeneration,
  invalidProgressionResponse,
  validContinuation,
  validDecisions,
  validRecordSources,
} from "./recordExploreQueries";

type Address = Pick<ProgressionDirectionVisit, "record_key" | "visit_scope">;
const address = (target: Address) =>
  JSON.stringify([target.record_key, target.visit_scope]);
const key = (generation: string, target: Address) =>
  ["progression-directions", generation, address(target)] as const;

// Rebuild demand against the current drawing. Only record witnesses survive
// edits. The active reader and the picker still own their full result pages.
export class DirectionDemand {
  readonly visits = new Map<string, Address>();
  readonly repairs = new Map<string, BranchRead>();

  constructor(
    private client: Pick<QueryClient, "getQueryState">,
    readonly generation: string,
  ) {}

  page(
    subject: Extract<ProgressionTarget, { kind: "record" }>,
    family: "graph" | "requirements",
    direction: GraphDirection,
    read: BranchRead,
    initialProvider?: string,
    request = true,
  ): GraphBranchPage | undefined {
    const { record_key, visit_scope } = subject;
    const cached = this.client.getQueryState<ProgressionDirectionVisit>(
      key(this.generation, subject),
    )?.data;
    if (!cached) {
      if (request) this.visits.set(address(subject), { record_key, visit_scope });
      return;
    }
    const evidence = cached.evidence;
    if (!evidence) return;
    if (family === "requirements") {
      if (direction === "up" && evidence.prerequisites)
        return { kind: "prerequisites", prerequisites: evidence.prerequisites };
      if (direction === "down" && evidence.required_by) {
        return { kind: "required_by", page: evidence.required_by };
      }
    } else {
      const path = direction === "up" ? "incoming" : "outgoing";
      const page = evidence[path];
      if (page) {
        const d = page.decisions;
        if (
          d &&
          (direction === "up"
            ? d.direct_options || !validRecordSources(record_key, d.choices)
            : !validDecisions(record_key, visit_scope, d, initialProvider))
        )
          return;
        return {
          kind: "graph",
          direction: path,
          offset: 0,
          subject: { kind: "record", record_key },
          page: { ...page, dependents: [] },
        };
      }
    }
    // A missing family on a verified visit is a truncated first page.
    // A continuation cursor on a present family never comes through here.
    if (request) this.repairs.set(JSON.stringify(read.queryKey), read);
  }

  next(failed: ReadonlySet<string>) {
    const request: ProgressionDirectionRequest = {
      artifact_generation: this.generation,
      visits: [],
    };
    const encoder = new TextEncoder();
    let bytes = encoder.encode(JSON.stringify(request)).length;
    for (const [id, target] of this.visits) {
      if (failed.has(id)) continue;
      bytes += encoder.encode(JSON.stringify(target)).length + 1;
      if (bytes > 192 * 1024) break;
      request.visits.push(target);
      if (request.visits.length === 32) break;
    }
    return request;
  }
}

// An omitted family needs a repair. A malformed family cannot establish
// coverage and must never reach the synchronous graph traversal.
function validTree(tree: ProgressionRequirementView[]): boolean {
  return (
    Array.isArray(tree) &&
    tree.every(
      (entry) =>
        typeof entry?.path === "string" &&
        typeof entry.body?.kind === "string" &&
        validTree(requirementChildren(entry)),
    )
  );
}

function validEntries(entries: ProgressionEntryView[]) {
  return (
    Array.isArray(entries) &&
    entries.every(
      (entry) =>
        !!entry?.navigation?.record_key &&
        validTree(entry.requirements) &&
        Array.isArray(entry.witnesses) &&
        [entry.actions, entry.facts, entry.routes].every(
          (field) => field === undefined || Array.isArray(field),
        ),
    )
  );
}

function validGraphFamily(page: ProgressionDirectionGraph) {
  if (
    !page ||
    !validContinuation(page) ||
    ![page.links, page.contributions].every(
      (links) =>
        Array.isArray(links) && links.every((link) => link?.neighbor && link.route),
    ) ||
    !Array.isArray(page.facts) ||
    !validEntries(page.record_routes)
  )
    return false;
  const d = page.decisions;
  if (d === undefined) return true;
  if (!d || typeof d !== "object" || Array.isArray(d)) return false;
  const options = d.direct_options;
  return (
    [d.choices, d.facts, ...Object.values(d.scheduled ?? {})].every(
      (links) =>
        links === undefined ||
        (Array.isArray(links) && links.every((link) => link?.subject)),
    ) &&
    (options === undefined ||
      (!!options &&
        validContinuation(options) &&
        Array.isArray(options.entries) &&
        options.entries.every(
          (entry) =>
            entry?.navigation?.record_key &&
            Array.isArray(entry.routes) &&
            entry.requirements,
        )))
  );
}

function validEvidence({ evidence }: ProgressionDirectionVisit) {
  if (evidence === undefined) return true;
  if (!evidence || typeof evidence !== "object" || Array.isArray(evidence))
    return false;
  const { prerequisites, required_by, incoming, outgoing } = evidence;
  return (
    (prerequisites === undefined || validTree(prerequisites)) &&
    (required_by === undefined ||
      (!!required_by &&
        validEntries(required_by.entries) &&
        validContinuation(required_by))) &&
    (incoming === undefined || validGraphFamily(incoming)) &&
    (outgoing === undefined || validGraphFamily(outgoing))
  );
}

export async function loadDirections(
  client: QueryClient,
  request: ProgressionDirectionRequest,
  live: () => boolean,
  failed: Set<string>,
) {
  const { artifact_generation: generation, visits } = request;
  const meta = boundReferenceMeta(generation);
  try {
    const response = await client.fetchQuery({
      queryKey: ["progression-direction-batch", generation, visits],
      meta,
      gcTime: 0,
      retry: false,
      queryFn: async ({ signal }) => {
        const result = await getProgressionDirections(request, signal);
        if (result.artifact_generation !== generation) throw changedGeneration();
        if (
          result.visits.length !== visits.length ||
          result.visits.some(
            (row, i) =>
              row.record_key !== visits[i].record_key ||
              row.visit_scope !== visits[i].visit_scope ||
              !validEvidence(row),
          )
        )
          throw invalidProgressionResponse();
        return result;
      },
    });
    if (!live()) return;
    for (const row of response.visits) {
      // No observers per card. Notify the session once after the entire batch.
      const queryKey = key(generation, row);
      client
        .getQueryCache()
        .build(client, { queryKey, meta, gcTime: 5 * 60 * 1000 })
        .setData(row);
    }
  } catch (error) {
    for (const visit of visits)
      failed.add(
        address({
          record_key: visit.record_key,
          visit_scope: visit.visit_scope ?? undefined,
        }),
      );
    throw error;
  }
}
