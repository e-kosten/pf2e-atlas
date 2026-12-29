import { isCollection, progressionContextQuery } from "./progressionContextQueries";
import { readListState } from "./progressionPathVisit";
import type { GraphVisitSnapshot } from "./progressionGraphSession";
import type { ProviderDisclosures } from "./progressionAccessGroups";

import { queryOptions, type QueryClient } from "@tanstack/react-query";
import { AtlasApiError } from "../../api/atlasApi";
import type {
  ProgressionTarget,
  ProgressionFocus,
  ProgressionMode,
} from "../../app/progressionLocation";
import type { RecordNavigationView } from "../../generated/atlas";
import { boundReferenceMeta } from "../queries/referenceQueries";
import {
  progressionVisitKey,
  recordVisitSubject,
  type ContributionFocus,
} from "./progressionVisit";
import {
  prepareProgressionList,
  prepareRecordProgressionGraph,
  progressionGraphIncomingQuery,
  progressionGraphRootQuery,
  progressionQuery,
  type ProgressionGraphRootRead,
  type ProgressionOverview,
  progressionOverviewQuery,
  type ProgressionRecordRoot,
  type ProgressionContributionRead,
  choiceOverviewQuery,
  type ChoiceOverview,
  requirementOverviewQuery,
  type RequirementOverview,
} from "./recordExploreQueries";
import type { SubjectActivation } from "./ProgressionSubjectLink";

type FocusedGroup = {
  initialContribution: ProgressionContributionRead;
  initialFocus: ContributionFocus;
};

export type WorkspaceRoot = {
  focus?: ProgressionFocus;
  group?: FocusedGroup;
  subject: ProgressionTarget;
  generation: string;
} & (
  | {
      kind: "record";
      detail: ProgressionRecordRoot;
      rules?: { title: string; navigation: RecordNavigationView };
    }
  | { kind: "requirement"; overview: RequirementOverview }
  | {
      kind: "choice";
      subject: Extract<ProgressionTarget, { kind: "choice" | "pool" }>;
      overview: ChoiceOverview;
    }
);

function recordWorkspaceRoot(
  view: ProgressionOverview | ProgressionGraphRootRead,
  subject: ProgressionTarget,
): WorkspaceRoot | undefined {
  const header = view.result.workspace_header;
  if (!header?.has_progression) return;
  const { navigation, level, title } = view.record;
  const generation = view.artifact_generation;
  const detail: ProgressionRecordRoot = {
    artifact_generation: generation,
    selected: navigation,
    record: {
      record_key: navigation.record_key,
      level: level ?? null,
      title,
      identity: view.record.identity,
    },
    progression: header.has_progression,
    visitScope: subject.visit_scope,
  };
  const rules = header.rules && {
    title: header.rules.kind === "class" ? "Class rules" : "Archetype rules",
    navigation: header.rules.navigation,
  };
  return { kind: "record", detail, subject, generation, rules };
}

export async function preparePath(
  client: QueryClient,
  destination: ProgressionTarget,
  generation: string,
) {
  const context = await client.fetchQuery(
    progressionContextQuery(destination, generation),
  );
  if (destination.kind === "requirement" && isCollection(destination, context))
    await client.fetchQuery(
      choiceOverviewQuery(
        destination.key,
        generation,
        destination.visit_scope,
        destination.kind,
      ),
    );
  return context;
}

export function workspaceRoot(
  client: QueryClient,
  generation?: string,
  subject?: ProgressionTarget,
  mode: ProgressionMode = "list",
  focus?: ProgressionFocus,
) {
  return queryOptions({
    queryKey: [
      "progression-workspace",
      generation,
      subject,
      // A focused root owns only the common header and verified group.
      // Staging prepares each view independently. Keep that root mounted
      // across a switch even if the original contribution query has expired.
      focus ?? (subject?.kind === "record" ? mode : undefined),
    ],
    meta: boundReferenceMeta(generation),
    enabled: Boolean(generation && subject),
    staleTime: Infinity,
    retry: false,
    initialData: (): WorkspaceRoot | undefined => {
      if (!generation || !subject || focus) return;
      if (subject.kind === "choice" || subject.kind === "pool") {
        const overview = client.getQueryData(
          choiceOverviewQuery(
            subject.key,
            generation,
            subject.visit_scope,
            subject.kind,
          ).queryKey,
        );
        return overview && ({ kind: "choice", overview, subject, generation } as const);
      }
      if (subject.kind === "requirement") {
        const overview = client.getQueryData(
          requirementOverviewQuery(subject.key, generation, {
            scope: subject.visit_scope,
          }).queryKey,
        );
        return (
          overview && ({ kind: "requirement", overview, subject, generation } as const)
        );
      }
      const view =
        mode === "graph"
          ? client.getQueryData(
              progressionGraphRootQuery(
                subject.record_key,
                generation,
                subject.visit_scope,
              ).queryKey,
            )
          : client.getQueryData(
              progressionOverviewQuery(
                subject.record_key,
                generation,
                subject.visit_scope,
              ).queryKey,
            );
      // Staged mode switches already prepared this read. Adopt its header before paint.
      return view && recordWorkspaceRoot(view, subject);
    },
    queryFn: async ({ signal }): Promise<WorkspaceRoot> => {
      if (!subject || !generation) throw new Error("Missing progression subject");
      if (subject.kind === "choice" || subject.kind === "pool") {
        const overview = await client.fetchQuery(
          choiceOverviewQuery(
            subject.key,
            generation,
            subject.visit_scope,
            subject.kind,
          ),
        );
        signal.throwIfAborted();
        return { kind: "choice", overview, subject, generation };
      }
      if (subject.kind === "requirement") {
        const overview = await client.fetchQuery(
          requirementOverviewQuery(subject.key, generation, {
            scope: subject.visit_scope,
          }),
        );
        signal.throwIfAborted();
        return { kind: "requirement", overview, subject, generation };
      }
      let record: WorkspaceRoot | undefined;
      if (mode === "graph") {
        const graph = await client.fetchQuery(
          progressionGraphRootQuery(
            subject.record_key,
            generation,
            subject.visit_scope,
          ),
        );
        signal.throwIfAborted();
        record = recordWorkspaceRoot(graph, subject);
      }
      if (mode === "list") {
        const list = await client.fetchQuery(
          progressionOverviewQuery(subject.record_key, generation, subject.visit_scope),
        );
        signal.throwIfAborted();
        record = recordWorkspaceRoot(list, subject);
      }
      if (!record)
        throw new AtlasApiError(404, "This record has no progression to explore.");
      if (focus) {
        const { provider, contributor, decision, target, role } = focus;
        if (provider !== subject.record_key)
          throw new AtlasApiError(400, "Invalid choice provider");
        const focused = await client.fetchQuery(
          progressionQuery(
            provider,
            generation,
            {
              kind: "contribution",
              contributor,
              decision,
              target,
              role,
            },
            false,
            subject.visit_scope,
          ),
        );
        signal.throwIfAborted();
        const link = focused.result.page.links.find(
          (l) =>
            l.neighbor.subject.kind === "record" &&
            l.neighbor.subject.record_key === target,
        );
        if (!link?.contribution)
          throw new AtlasApiError(404, "This progression route is unavailable.");
        record.focus = focus;
        record.group = {
          initialContribution: focused,
          initialFocus: {
            decision: link.contribution.decision_id,
            group: link.contribution.group_id,
            member: link.route.id,
          },
        };
      }
      return record;
    },
  });
}

export function workspaceVisitSubject(root: WorkspaceRoot) {
  return root.kind === "record"
    ? recordVisitSubject(root.detail)
    : { ...root.overview.node.subject, visit_scope: root.subject.visit_scope };
}

export async function prepareListTransfer(
  client: QueryClient,
  generation: string,
  inspected: ProgressionTarget,
  current: () => boolean,
) {
  const [next] = await Promise.all([
    client.fetchQuery(workspaceRoot(client, generation, inspected, "list")),
    preparePath(client, inspected, generation),
  ]);
  if (!current()) return;
  const selection = workspaceVisitSubject(next);
  if (next.kind === "record") {
    await prepareProgressionList(
      client,
      next.detail.selected.record_key,
      generation,
      next.detail.visitScope,
      true,
    );
  }
  if (!current()) return;
  return selection;
}

// Prepare the exact read and layout without opening a visit. The workspace
// publishes only after both this request and any finder origin are still live.
export async function prepareWorkspaceDestination({
  client,
  generation,
  intent,
  destination,
  active,
  scoped,
  current,
  snapshot,
  host,
}: {
  client: QueryClient;
  generation: string;
  intent: SubjectActivation;
  destination: ProgressionTarget;
  active?: WorkspaceRoot;
  scoped: string;
  current: () => boolean;
  snapshot: () => GraphVisitSnapshot | undefined;
  host: () => HTMLElement | null;
}) {
  const { mode, edit } = intent;
  const owner = active && workspaceVisitSubject(active);
  const [next, context] = await Promise.all([
    client.fetchQuery(
      workspaceRoot(client, generation, destination, mode, intent.focus),
    ),
    preparePath(client, destination, generation),
    mode === "graph" && intent.fromResults && destination.kind === "record"
      ? client.fetchQuery(
          progressionGraphIncomingQuery(
            destination.record_key,
            generation,
            destination.visit_scope,
          ),
        )
      : undefined,
  ]);
  if (!current()) return;
  const remembered =
    edit &&
    owner &&
    active &&
    readListState(
      client,
      scoped,
      generation,
      owner,
      active.subject,
      destination,
      mode ?? "list",
    );
  let seedGraph: ((client: QueryClient, visit: string) => void) | undefined;
  if (mode === "graph") {
    const surface = host();
    if (!surface) return;
    const [{ prepareProgressionGraph }, root] = await Promise.all([
      import("./ProgressionGraph"),
      next.kind === "record"
        ? prepareRecordProgressionGraph(client, next.detail)
        : next,
    ]);
    if (!current()) return;
    seedGraph = await prepareProgressionGraph(
      root,
      surface,
      edit ? snapshot : undefined,
      client,
    );
  } else if (next.kind === "record") {
    await prepareProgressionList(
      client,
      next.detail.selected.record_key,
      generation,
      next.detail.visitScope,
      !!edit,
    );
  }
  const prior = snapshot();
  const carried =
    mode !== "graph" && !intent.fromResults && prior?.frame
      ? (await import("./progressionGraphSession")).transferGraph(
          prior,
          destination,
          context.anchor,
          generation,
        )
      : undefined;
  if (!current()) return;
  const options = Boolean(
    intent.openOptions &&
    ((next.kind === "choice" && next.overview.options) ||
      (next.kind === "requirement" && isCollection(next.subject, context))),
  );

  function seedVisit(scopedVisit: string) {
    seedGraph?.(client, scopedVisit);
    const selection = workspaceVisitSubject(next);
    if (carried)
      client.setQueryData(
        progressionVisitKey(scopedVisit, generation, selection, "graph"),
        carried,
      );
    if (remembered?.view)
      client.setQueryData(
        progressionVisitKey(scopedVisit, generation, selection, "view"),
        remembered.view,
      );
    if (remembered?.expanded)
      client.setQueryData(
        progressionVisitKey(scopedVisit, generation, selection, "expanded"),
        remembered.expanded,
      );
    if (
      next.kind === "requirement" &&
      active?.kind === "record" &&
      !intent.fromResults
    ) {
      client.setQueryData<ProviderDisclosures>(
        progressionVisitKey(scopedVisit, generation, next.subject, "expanded"),
        { origin: active.detail.selected.record_key, overrides: {} },
      );
    }
  }
  return { next, options, seedVisit };
}
