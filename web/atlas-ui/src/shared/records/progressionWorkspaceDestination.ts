import { isCollection, progressionContextQuery } from "./progressionContextQueries";
import { readListState } from "./progressionPathVisit";
import type { GraphVisitSnapshot } from "./progressionGraphSession";
import type { ProviderDisclosures } from "./progressionAccessGroups";

import {
  QueryObserver,
  queryOptions,
  type QueryKey,
  type FetchQueryOptions,
  type QueryClient,
} from "@tanstack/react-query";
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
  scheduleInspectionKey,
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
  spellMatch?: import("../../generated/atlas").ProgressionSearchAction;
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

// Subscribe for this visit while the child query runs. The last observer to
// leave cancels the transport, while a second visit may keep sharing the read.
async function visitRead<T, Key extends QueryKey>(
  client: QueryClient,
  options: FetchQueryOptions<T, Error, T, Key>,
  signal: AbortSignal,
) {
  signal.throwIfAborted();
  const observer = new QueryObserver(client, { ...options, enabled: false });
  const release = observer.subscribe(() => {});
  signal.addEventListener("abort", release, { once: true });
  try {
    return await client.fetchQuery(options);
  } finally {
    signal.removeEventListener("abort", release);
    release();
  }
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
      if (
        focus &&
        focus.contributor !== undefined &&
        (focus.provider !== subject.record_key ||
          !focus.contributor ||
          !focus.target ||
          new Set([focus.provider, focus.target, focus.contributor]).size !== 3 ||
          !/^\/[A-Za-z0-9_/-]+$/.test(focus.decision) ||
          (focus.role !== "offers" && focus.role !== "conditional_grants"))
      )
        throw new AtlasApiError(400, "Invalid progression route");
      const controller = new AbortController();
      const owner = AbortSignal.any([signal, controller.signal]);
      try {
        const root =
          mode === "graph"
            ? visitRead(
                client,
                progressionGraphRootQuery(
                  subject.record_key,
                  generation,
                  subject.visit_scope,
                ),
                owner,
              )
            : visitRead(
                client,
                progressionOverviewQuery(
                  subject.record_key,
                  generation,
                  subject.visit_scope,
                ),
                owner,
              );
        // Observe both failures immediately. The admitted root determines which
        // error is surfaced when both the provider and the focused route fail.
        const contribution =
          focus?.contributor &&
          visitRead(
            client,
            progressionQuery(
              focus.provider,
              generation,
              {
                kind: "contribution",
                contributor: focus.contributor,
                decision: focus.decision,
                target: focus.target,
                role: focus.role,
              },
              false,
              subject.visit_scope,
            ),
            owner,
          ).then(
            (view) => ({ view }),
            (error: unknown) => ({ error }),
          );
        const view = await root;
        owner.throwIfAborted();
        const record = recordWorkspaceRoot(view, subject);
        if (!record)
          throw new AtlasApiError(404, "This record has no progression to explore.");
        if (focus && focus.contributor === undefined) {
          // Re-read the bounded direct award from the other endpoint. Never
          // promote a caller-supplied target or stale generation to a match.
          if (
            focus.provider !== subject.record_key ||
            !focus.decision.startsWith("spell/" + generation + "/")
          )
            throw new AtlasApiError(
              400,
              "This spell path belongs to another reference.",
            );
          for (let number = 1; ; number++) {
            const result = await visitRead(
              client,
              progressionQuery(
                focus.target,
                generation,
                {
                  kind: "search_matches",
                  number,
                  filter: {
                    kind: "progression_from",
                    mode: "direct",
                    record_key: focus.provider,
                    link_types: [focus.role],
                  },
                },
                false,
              ),
              owner,
            );
            const match = result.result.actions.find(
              (a) =>
                a.provider === focus.provider &&
                a.target === focus.target &&
                a.role === focus.role &&
                a.spell &&
                "spell/" + generation + "/" + a.spell.address === focus.decision,
            );
            if (match) {
              record.focus = focus;
              record.spellMatch = match;
              break;
            }
            if (!result.result.page.has_more) break;
          }
          if (!record.spellMatch)
            throw new AtlasApiError(404, "This spell path is unavailable.");
        }
        if (focus && contribution) {
          const outcome = await contribution;
          owner.throwIfAborted();
          if ("error" in outcome) throw outcome.error;
          const focused = outcome.view;
          const { target } = focus;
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
      } finally {
        controller.abort();
      }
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
    // Carry only the inspected level. Resolve the offer and branch again
    // from the newly qualified links, falling back if that level is absent.
    if (remembered?.scheduleLevel != null)
      client.setQueryData(scheduleInspectionKey(scopedVisit, generation, selection), {
        level: remembered.scheduleLevel,
      });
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
