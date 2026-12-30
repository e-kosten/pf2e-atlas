import { groupRemoval } from "./progressionGraphProposal";
import { groupIdFor, displayedGroupEdge } from "./progressionGraphDisplay";
import { Button, Input, Popover } from "antd";
import { literalInputProps } from "../ui/forms/literalInputProps";
import type { ProgressionEdge } from "./progressionGraphLayout";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { Cable, Minus } from "lucide-react";
import { useRef, useState, type ComponentProps } from "react";
import { loadingFeedbackDelay } from "../ui/LoadingStatus";
import { ProgressionError } from "./ProgressionError";
import { GraphClearanceError } from "./progressionGraphSession";
import { useGraphRemoval } from "./ProgressionGraphRemoval";
import { useGraphEdits } from "./progressionGraphEditContext";
import { ProgressionGrants } from "./ProgressionOutcomes";
import { SpellProgression, SpellSources, SpellRules } from "./SpellProgression";
import { ProgressionCasting } from "./ProgressionCasting";
import { grantHasOverview } from "./progressionSections";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { ReadRecord } from "./ProgressionRelationship";
import { AccessRequirements } from "./ProgressionConnectionDetails";
import {
  accessLabel,
  connectionStyles,
  connectionTreatment,
} from "./progressionGraphPresentation";
import {
  graphSubject,
  isJoin,
  isComparison,
  relationUses,
  sharedReferenceChoices,
  shownDependents,
  type GraphRelation,
  type GraphPath,
  type GraphItem,
} from "./progressionGraphModel";
import {
  type InspectorSection,
  inspectorRowNode,
  inspectorRowKey,
  inspectorRowPresentation,
} from "./progressionGraphInspection";
import { sameTarget } from "./progressionContextQueries";
import { requirementChildren } from "./progressionRequirements";
import type { GraphFrame } from "./progressionGraphTransition";

export type FollowGraphEntry = (
  id: string,
  trigger: HTMLElement,
  path?: GraphPath,
) => void;

type ShowReference = ComponentProps<typeof AccessRequirements>["onReference"];

export function GraphSources({ item }: { item: GraphItem }) {
  const { graph, operate } = useGraphEdits();
  const rows = graph.inspection
    .get("up")
    ?.rows.filter((row) => isComparison(row.choice) && !row.connector);
  if (!rows?.length) return null;
  return (
    <section className="progression-graph__requirements" aria-label="Compare paths">
      <strong>Compare paths</strong>
      {rows?.map((row) => {
        const choice = row.choice;
        if (choice.kind !== "access" || !choice.comparison) return null;
        const { label, navigation, target } = inspectorRowPresentation(row, item, "up");
        const { comparison, supplier } = choice;
        const operation = graph.choiceOperation(choice);
        const limit = supplier?.choice.offer_maximum;
        const description = [
          comparison.label,
          limit != null && "Up to level " + limit,
          comparison.optionCount != null && comparison.optionCount + " options",
        ]
          .filter(Boolean)
          .join(" · ");
        return (
          <div
            className="progression-graph__compare"
            key={choice.id}
            data-inspector-row={choice.id}
          >
            <div>
              {target ? (
                <ProgressionSubjectLink subject={target} label={label} mode="graph">
                  {label}
                </ProgressionSubjectLink>
              ) : (
                label
              )}
              {navigation && (
                <ReadRecord navigation={navigation} label={"Read " + label} />
              )}
              <div className="progression-graph__meta">{description}</div>
            </div>
            <Button
              type="link"
              size="small"
              aria-label={"Compare " + label + " and " + description}
              loading={
                operation?.status === "pending"
                  ? { delay: loadingFeedbackDelay }
                  : false
              }
              onClick={(e) =>
                operate(
                  { kind: "add", id: graph.selected, direction: "up", choice },
                  e.currentTarget,
                )
              }
            >
              Compare
            </Button>
          </div>
        );
      })}
    </section>
  );
}

export function SourceFacts({
  sections,
  incoming,
}: {
  sections: InspectorSection[];
  incoming: InspectorSection[];
}) {
  const { graph } = useGraphEdits();
  const schedules = {
    isOpen: (id: string) => graph.disclosures?.get(id) === true,
    setOpen: graph.setDisclosure,
  };
  // Keep the spell schedule and source details in the inspector. The card's
  // connection picker owns edits, including the underlying spell offers.
  return [
    ...incoming.filter((group) => group.outcome === "spellcasting"),
    ...sections,
  ].map((group) => {
    const reverse = incoming.includes(group);
    const offers = group.rows.flatMap((row) =>
      "choice" in row && row.choice.kind === "access" && row.choice.action?.step?.spell
        ? [row.choice.action]
        : [],
    );
    const effects = group.rows.flatMap((row) => {
      if (reverse || !("choice" in row) || row.choice.kind !== "access") return [];
      const { route, item } = row.choice;
      if (
        route.kind !== "effect" ||
        route.outcome.effect.kind !== "advancement" ||
        route.outcome.effect.value.kind !== "spell" ||
        !item.target
      )
        return [];
      return [
        {
          route,
          neighbor: {
            label: item.label,
            subject: item.target,
            level: item.level ?? null,
            navigation: item.navigation ?? null,
          },
        },
      ];
    });
    const notes = group.kind !== "direct_options" ? group.notes : undefined;
    const grants = group.grants?.filter(grantHasOverview);
    if (
      !notes?.length &&
      !grants?.length &&
      !group.casting &&
      !offers.length &&
      !effects.length
    )
      return null;
    return (
      <section
        aria-label={group.title}
        className="progression-graph__requirements"
        key={(reverse ? "up/" : "down/") + group.key}
        data-inspector-row={group.key}
      >
        <strong>{group.title}</strong>
        {notes?.map((note) => (
          <p key={note}>{note}</p>
        ))}
        {!!grants?.length && (
          <ProgressionGrants grants={grants} schedules={schedules} />
        )}
        {offers.length > 0 ? (
          reverse ? (
            <SpellSources
              frame={graph.selected}
              links={offers}
              generation={graph.generation}
            />
          ) : (
            <SpellProgression
              links={offers}
              generation={graph.generation}
              schedule={group.casting}
              frame={graph.selected}
            />
          )
        ) : (
          group.casting && (
            <ProgressionCasting
              compact
              identity={JSON.stringify([
                graph.generation,
                graph.selected,
                group.casting.feature.record_key,
              ])}
              schedule={group.casting}
            />
          )
        )}
        {effects.length > 0 && <SpellRules connections={effects} offers={offers} />}
      </section>
    );
  });
}

// Keep access qualifiers separate from the authored expression. Trace a leg
// through floating joins to the owner before reading the full requirement.
export function expressionFor(frame: GraphFrame, id: string, edge?: GraphRelation) {
  const target = edge?.target ?? id;
  const item = frame.canvas.items.get(target);
  if (!item) return;
  const owner = isJoin(item) ? shownDependents(frame.canvas, target)[0] : target;
  if (!owner) return;
  const entries = frame.graph.requirements.get(owner);
  if (!entries?.length) return;
  return { owner, entries, selected: edge?.witnesses?.[0]?.clause.path };
}

export function GraphRequirements({
  id,
  edge,
  onReference,
}: {
  id: string;
  edge?: GraphRelation;
  onReference: ShowReference;
}) {
  const { graph, operate } = useGraphEdits();
  const { frame } = graph;
  if (!frame) return null;
  const rule = expressionFor(frame, id, edge);
  const owner = rule?.owner ?? id;
  const hidden = [...(frame.graph.hidden ?? [])].filter(
    ([, input]) => input.owner === owner,
  );
  const target = frame.canvas.items.get(id);
  const showExpression = rule && (edge || (target && isJoin(target)));
  if (!showExpression && !hidden.length) return null;
  return (
    <div className="progression-graph__requirements" data-inspector-row="expression">
      {showExpression && (
        <>
          <h5>Prerequisites for {frame.canvas.items.get(owner)?.label}</h5>
          <AccessRequirements
            requirements={rule.entries}
            selectedPath={rule.selected}
            onReference={onReference}
            bookmarkPaths
          />
        </>
      )}
      {hidden.map(([key, input]) => (
        <div key={key} className="progression-graph__source">
          <span>{input.label} · Hidden input</span>
          <Button
            type="link"
            size="small"
            aria-label={"Restore " + input.label}
            onClick={(e) =>
              operate({ kind: "restore", id: owner, key }, e.currentTarget)
            }
          >
            Restore
          </Button>
        </div>
      ))}
    </div>
  );
}

// Represent each original occurrence once even on a shared painted stroke.
function connectionUses(frame: GraphFrame, edge: GraphRelation) {
  const choices = new Map<string, string>();
  for (const witness of edge.witnesses ?? []) {
    if (requirementChildren(witness.clause).length) continue;
    choices.set(witness.id, witness.clause.label);
  }
  for (const contribution of edge.contributions ?? []) {
    choices.set(
      contribution.id,
      [
        contribution.contribution.provider.label,
        contribution.contribution.input.label,
        frame.canvas.items.get(contribution.target)?.label,
      ].join(" · "),
    );
  }
  if (!edge.contributions?.length)
    for (const route of edge.access ?? []) {
      const [key] = relationUses({ ...edge, witnesses: undefined, access: [route] });
      choices.set(
        key,
        [accessLabel(route), route.path?.label, route.path?.evidence?.label]
          .filter(Boolean)
          .join(" · "),
      );
    }
  return choices;
}

export function ChoiceLinks({ item }: { item: GraphItem }) {
  const { graph } = useGraphEdits();
  const relationship = graph.relationship;
  if (relationship?.kind !== "choice") return null;
  const { target, navigation, label } = inspectorRowPresentation(
    relationship.row,
    item,
    relationship.direction,
  );
  if (!target && !navigation) return null;
  return (
    <div className="progression-graph__connection-actions">
      <div className="progression-graph__source">
        {target && (
          <ProgressionSubjectLink
            subject={target}
            label={label}
            mode="graph"
            accessibleLabel={"Explore from " + label}
          >
            Explore from {label}
          </ProgressionSubjectLink>
        )}
        {navigation && <ReadRecord navigation={navigation} label={"Read " + label} />}
      </div>
    </div>
  );
}

export function ConnectionActions({
  edge,
  follow,
  readTarget,
}: {
  edge: GraphRelation;
  readTarget?: boolean;
  follow: FollowGraphEntry;
}) {
  const { graph, operate } = useGraphEdits();
  const { frame } = graph;
  if (!frame) return null;
  const uses = connectionUses(frame, edge);
  const from = frame.canvas.items.get(edge.source)!;
  const to = frame.canvas.items.get(edge.target)!;
  const paths = edge.access?.flatMap((r) => (r.path ? [r.path] : []));
  const path =
    paths?.length === 1
      ? paths[0]
      : paths?.find(
          (p) => graph.activeTarget && sameTarget(p.owner, graph.activeTarget),
        );
  const endpoints = [
    { id: edge.source, item: from },
    { id: edge.target, item: to },
  ];
  return (
    <div className="progression-graph__connection-actions">
      {endpoints.map(({ id, item }) => {
        const target = graphSubject(item);
        if (isJoin(item)) return null;
        return (
          <div className="progression-graph__source" key={id}>
            <Button
              type="link"
              size="small"
              aria-label={"Follow " + item.label + " in graph"}
              onClick={(e) => follow(id, e.currentTarget, path)}
            >
              Follow {item.label}
            </Button>
            {target && (
              <ProgressionSubjectLink
                subject={target}
                label={item.label}
                mode="graph"
                accessibleLabel={"Explore from " + item.label}
              >
                Explore
              </ProgressionSubjectLink>
            )}
            {item.navigation && !(readTarget && id === edge.target) && (
              <ReadRecord navigation={item.navigation} label={"Read " + item.label} />
            )}
          </div>
        );
      })}
      {sharedReferenceChoices(frame.graph, frame.contents, edge).map((choice) => (
        <div className="progression-graph__source" key={choice.id}>
          <span>{choice.label}</span>
          <Button
            size="small"
            type="text"
            aria-label={"Remove connection for " + choice.label}
            icon={<Minus size={14} />}
            onClick={(event) =>
              operate(
                { kind: "remove-reference", id: edge.source, choice },
                event.currentTarget,
              )
            }
          >
            Remove
          </Button>
        </div>
      ))}
      {[...uses].map(([key, label], index) => {
        const repeated =
          [...uses.values()].filter((value) => value === label).length > 1;
        const name =
          uses.size === 1
            ? from.label + " → " + to.label
            : label + (repeated ? " · " + (index + 1) : "");
        return (
          <div className="progression-graph__source" key={key}>
            {uses.size > 1 && <span>{name}</span>}
            <Button
              size="small"
              type="text"
              aria-label={"Remove connection " + name}
              icon={<Minus size={14} />}
              onClick={(e) =>
                operate(
                  { kind: "remove-connection", id: edge.source, use: key },
                  e.currentTarget,
                )
              }
            >
              {uses.size === 1 ? "Remove connection" : "Remove"}
            </Button>
          </div>
        );
      })}
    </div>
  );
}

function ConnectionRows({
  frame,
  edges,
  selected,
  follow,
  close,
  trigger,
  inspect,
}: {
  frame: GraphFrame;
  edges: GraphRelation[];
  selected: string;
  follow: FollowGraphEntry;
  close: () => void;
  trigger: () => HTMLElement;
  inspect: (id: string, trigger: HTMLElement) => void;
}) {
  return edges.map((edge) => {
    const inbound = edge.target === selected;
    const id = inbound ? edge.source : edge.target;
    const peer = frame.canvas.items.get(id)!;
    return (
      <div key={edge.id} className="progression-graph__source">
        <Button
          type="text"
          size="small"
          aria-label={"Details for " + peer.label}
          onClick={() => {
            const origin = trigger();
            close();
            inspect(edge.id, origin);
          }}
        >
          <span>
            {peer.label}
            <small>
              {inbound ? "Incoming" : "Outgoing"} ·{" "}
              {connectionStyles[connectionTreatment(edge)].label}
              {frame.branch &&
                !frame.branch.shown.relations.has(edge.id) &&
                " · Outside this branch"}
            </small>
          </span>
        </Button>
        {!isJoin(peer) && (
          <Button
            type="link"
            size="small"
            aria-label={"Follow " + peer.label + " in graph"}
            onClick={() => {
              const origin = trigger();
              close();
              follow(
                id,
                origin,
                edge.access?.length === 1 ? edge.access[0].path : undefined,
              );
            }}
          >
            Follow
          </Button>
        )}
      </div>
    );
  });
}

export function RemoveGroupConnections({
  groupId,
  heading = false,
  tabIndex,
}: {
  groupId: string;
  heading?: boolean;
  tabIndex?: number;
}) {
  const { graph, operate } = useGraphEdits();
  const removal = useGraphRemoval();
  const { frame } = graph;
  const group = frame && displayedGroupEdge(frame.layout, groupId)?.group;
  if (!frame || !group) return null;
  const edit = groupRemoval(frame, groupId);
  if (!edit) return null;
  const endpoint = frame.canvas.items.get(edit.id)!;
  const count = edit.members.length;
  const name =
    group.role === "providers"
      ? "connections from " + group.label + " to " + endpoint.label
      : "connections from " + endpoint.label + " to " + group.label;
  return (
    <Button
      type="text"
      size="small"
      tabIndex={tabIndex}
      className={heading ? "progression-graph__remove-group" : undefined}
      disabled={removal?.active || graph.batchPending || !!graph.staleError}
      aria-label={heading ? "Remove " + count + " " + name : "Remove " + name}
      icon={<Minus size={14} />}
      onClick={(event) => {
        operate(edit, event.currentTarget);
      }}
    >
      Remove {count}
    </Button>
  );
}

// A shared stroke can represent just one part of a provider's inventory.
// Its endpoints and exact cuts come only from that stroke's current frame.
export function SharedConnections({
  line,
  restore,
  close,
  inspect,
  follow,
}: {
  line?: { edge: ProgressionEdge; x: number; y: number; keyboard: boolean };
  close: () => void;
  restore: (id: string) => void;
  inspect: (id: string) => void;
  follow: FollowGraphEntry;
}) {
  const { graph, inspect: inspectCard } = useGraphEdits();
  const anchor = useRef<HTMLSpanElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  const [search, setSearch] = useState("");
  const { frame } = graph;
  const group = line?.edge.group;
  const members = group?.members;
  const endpoint = group?.endpoint;
  const common = endpoint && frame?.canvas.items.get(endpoint);
  const incoming = group?.role === "providers";
  const query = search.trim().toLocaleLowerCase();
  const filtered =
    members
      ?.filter((m) => m.item.label.toLocaleLowerCase().includes(query))
      .map((m) => m.relation) ?? [];
  const [last, setLast] = useState(line);
  if (line !== last) {
    setLast(line);
    setSearch("");
  }
  return (
    <Popover
      trigger="click"
      open={!!line}
      onOpenChange={(open) => {
        if (!open) close();
      }}
      motion={{ motionName: "" }}
      destroyOnHidden
      arrow={false}
      afterOpenChange={(open) => {
        if (open && line?.keyboard)
          panel.current
            ?.querySelector<HTMLElement>("input,button")
            ?.focus({ preventScroll: true });
      }}
      getPopupContainer={(element) =>
        element.closest<HTMLElement>(".progression-graph__body") ?? document.body
      }
      content={
        frame &&
        group &&
        common &&
        endpoint &&
        line && (
          <div
            ref={panel}
            className="progression-graph__connections"
            role="dialog"
            aria-label={
              (incoming ? "Connections to " : "Connections from ") + common.label
            }
            onKeyDownCapture={(event) => {
              if (event.key === "Escape") {
                event.stopPropagation();
                event.preventDefault();
                close();
                restore(line.edge.id);
              }
            }}
          >
            <div className="progression-graph__source">
              <Button
                type="link"
                size="small"
                onClick={() => {
                  close();
                  inspectCard(endpoint);
                }}
              >
                {incoming ? "To " : "From "}
                {common.label}
              </Button>
              {!query && <RemoveGroupConnections groupId={groupIdFor(line.edge)} />}
            </div>
            {group.members.length > 6 && (
              <Input
                {...literalInputProps}
                aria-label="Filter connections"
                placeholder="Filter connections"
                value={search}
                onChange={(event) => setSearch(event.target.value)}
                allowClear
              />
            )}
            <ConnectionRows
              frame={frame}
              selected={endpoint}
              edges={filtered}
              follow={follow}
              inspect={inspect}
              trigger={() => anchor.current!}
              close={() => close()}
            />
            {!filtered.length && <div role="status">No matching connections</div>}
          </div>
        )
      }
    >
      <span
        ref={anchor}
        className="progression-graph__line-anchor"
        style={{ left: line?.x, top: line?.y }}
      />
    </Popover>
  );
}

export function ConnectionChooser({
  openConnection,
  follow,
}: {
  openConnection: (edge: string, trigger: HTMLElement) => void;
  follow: FollowGraphEntry;
}) {
  const { graph, operate } = useGraphEdits();
  const { selected, frame } = graph;
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const panel = useRef<HTMLDivElement>(null);
  if (!frame) return null;
  const edges = [...frame.canvas.relations.values()].filter(
    (edge) => edge.source === selected || edge.target === selected,
  );
  const proofs = (["up", "down"] as const).flatMap((direction) =>
    (graph.inspection.get(direction)?.rows ?? []).flatMap((row) =>
      row.via ? [{ direction, row }] : [],
    ),
  );
  if (!edges.length && !proofs.length) return null;
  return (
    <Popover
      placement="bottom"
      trigger="click"
      open={open}
      onOpenChange={setOpen}
      afterOpenChange={(opened) => {
        if (opened && document.activeElement === trigger.current)
          panel.current?.querySelector("button")?.focus({ preventScroll: true });
      }}
      destroyOnHidden
      arrow={false}
      getPopupContainer={(button) =>
        button.closest<HTMLElement>(".progression-graph__body") ?? document.body
      }
      content={
        <div
          ref={panel}
          className="progression-graph__connections"
          role="dialog"
          aria-label="Connections"
          onKeyDownCapture={(e) => {
            if (e.key === "Escape") {
              e.preventDefault();
              e.stopPropagation();
              setOpen(false);
              trigger.current?.focus({ preventScroll: true });
            }
          }}
        >
          <ConnectionRows
            frame={frame}
            edges={edges}
            selected={selected}
            follow={follow}
            trigger={() => trigger.current!}
            close={() => setOpen(false)}
            inspect={openConnection}
          />
          {proofs.map(({ direction, row }) => {
            const id = inspectorRowNode(row, direction);
            const label = (id && frame.canvas.items.get(id)?.label) || row.choice.label;
            return (
              <div className="progression-graph__source" key={inspectorRowKey(row)}>
                <span>
                  {label} · Via {row.via}
                  {frame.branch &&
                    id &&
                    !frame.branch.shown.items.has(id) &&
                    " · Outside this branch"}
                </span>
                <Button
                  type="link"
                  size="small"
                  aria-label={
                    (row.connector ? "Remove" : "Draw") + " direct line for " + label
                  }
                  onClick={(e) =>
                    operate(
                      row.connector
                        ? { kind: "unpin", id: selected, key: row.choice.id }
                        : {
                            kind: "draw-line",
                            id: selected,
                            direction,
                            choice: row.choice,
                          },
                      e.currentTarget,
                    )
                  }
                >
                  {row.connector ? "Remove direct line" : "Draw direct line"}
                </Button>
              </div>
            );
          })}
        </div>
      }
    >
      <PaneIconButton
        label="Inspect connections"
        title="Connections"
        icon={<Cable size={16} aria-hidden />}
        aria-expanded={open}
        aria-haspopup="dialog"
        ref={trigger}
        onClick={() => setOpen(!open)}
      />
    </Popover>
  );
}
export function GraphActionError({
  error,
  onReload,
  reloadLabel,
}: {
  error: Error;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  if (error instanceof GraphClearanceError)
    return (
      <div className="progression-graph__meta" role="status">
        Previous graph kept. This update couldn’t be drawn clearly.{" "}
        {error.retry ? (
          <Button type="link" size="small" onClick={error.retry}>
            {error.expanding ? "Rearrange and add" : "Rearrange and remove"}
          </Button>
        ) : (
          "Try another layout or remove a branch."
        )}
      </div>
    );
  return (
    <ProgressionError error={error} onReload={onReload} reloadLabel={reloadLabel} />
  );
}
