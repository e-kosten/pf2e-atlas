import { AdditionalInputs } from "./ProgressionGraphEdits";
import { isCollection } from "./progressionContextQueries";
import { SourceRecord } from "./ChoiceProgression";
import { opensOptions } from "./ProgressionListLinks";
import type { ProgressionTarget } from "../../app/progressionLocation";
import { conditionRows } from "./progressionRequirements";
import { ProgressionInspectorGroup } from "./ProgressionInspectorGroup";
import { requirementPhrase } from "./progressionRequirementPresentation";
import {
  accessSelector,
  levelGroupFacts,
  qualificationDetails,
} from "./progressionAccessPresentation";
import { ProgressionAccessRows, type GroupState } from "./ProgressionAccessRows";
import { recordCaptions } from "./progressionRecordIdentity";
import { requirementChildren } from "./progressionRequirements";
import { ProgressionRelationshipIdentity, ReadRecord } from "./ProgressionRelationship";
import { useQuery } from "@tanstack/react-query";
import { GraphPathChooser } from "./GraphPathChooser";
import { Button } from "antd";
import { Plus, Minus, Info, LocateFixed } from "lucide-react";
import type { MouseEvent, ReactNode } from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import type { RecordNavigationView } from "../../generated/atlas";
import { LoadingStatus, loadingFeedbackDelay } from "../ui/LoadingStatus";
import { InlineIconButton } from "../ui/actions/InlineAction";
import {
  contributionSegments,
  contributionEdgeId,
  graphNodeId,
  type Arrival,
  linkedTarget,
  type GraphChoice,
  type GraphDirection,
  type GraphItem,
  subjectId,
  type GraphPath,
} from "./progressionGraphModel";
import {
  GraphClearanceError,
  type useProgressionGraph,
  type BranchInspection,
  type BranchStatus,
  type GraphAction,
  type GraphScope,
  type Operation,
} from "./progressionGraphSession";
import { ProgressionGrants, SpellPoolLink } from "./ProgressionOutcomes";
import { ProgressionCasting } from "./ProgressionCasting";
import { memberRoleKey } from "./progressionContributionGroups";
import { ContributionSubject, DecisionHeading } from "./ProgressionContributions";
import {
  contributionSections,
  duplicateContributionCommands,
  levelSections,
  sectionOptions,
  type InspectedChoice,
  type InspectorSection,
  inspectorRowPresentation,
  inspectorRowNode,
  type InspectorRow,
} from "./progressionGraphInspection";
import { AccessRequirements } from "./ProgressionConnectionDetails";
import { downstreamConnections } from "./progressionGraphPresentation";
import { ProgressionError } from "./ProgressionError";
import { choiceMembersQuery } from "./recordExploreQueries";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";

export function GraphSection({
  section,
  direction,
  graph,
  complete,
  single,
  grouped,
  onHighlight: setHighlightKey,
  operate,
  rowHandlers,
  introduction,
  onReload,
  reloadLabel,
}: {
  section: InspectorSection;
  direction: GraphDirection;
  graph: ReturnType<typeof useProgressionGraph>;
  complete: boolean;
  single: boolean;
  grouped: boolean;
  onHighlight: (key?: string) => void;
  operate: (
    id: string,
    action: GraphAction,
    trigger: HTMLElement,
    choice?: GraphChoice,
    scope?: GraphScope,
  ) => void;
  introduction?: ReactNode;
  rowHandlers: Omit<Parameters<typeof InspectionRows>[0], "rows" | "direction">;
  onReload?: () => void;
  reloadLabel?: string;
}) {
  const { selected } = graph;
  const action = direction === "up" ? "collapse-up" : "collapse-down";
  return renderGroup(section);
  function renderGroup(group: InspectorSection, level = false): ReactNode {
    const levels = !grouped || level ? [] : levelSections(group);
    const inputs = level ? [] : contributionSections(group);
    const decisions = new Set(inputs.map((input) => input.contribution.decision_id));
    const ordinaryGrants = group.grants?.filter(
      ({ id, table }) => table || !decisions.has(id),
    );
    const first = group.rows[0];
    const context = group.contribution;
    const start =
      inputs.length > 0 && direction === "down" && group.kind !== "contributes_to";
    const key = JSON.stringify([selected, direction, group.key]);
    const traced = graph.context?.traced_member;
    const open =
      graph.disclosures?.get(key) ??
      (!!context ||
        !level ||
        section.rows.length <= 10 ||
        (!!traced &&
          group.rows.some(
            (row) =>
              "choice" in row &&
              row.choice.kind === "access" &&
              row.choice.route.path?.answer === traced,
          )));
    const duplicate =
      open && inputs.length > 0
        ? duplicateContributionCommands(group.rows, inputs)
        : undefined;
    const sameScope =
      open && inputs.length === 1 && group.rows.length === inputs[0].rows.length;
    const { total, shown, choices, display } = sectionOptions(group.rows, direction);
    // The visible row can draw its own path. Keep removal on the group,
    // and keep the draw command available when the row is collapsed.
    const singleMember = context && open && total === 1;
    const scope = { key: group.key, choices };
    const path =
      first && "choice" in first && first.choice.kind === "access"
        ? first.choice.route.path
        : undefined;
    const input = context?.input.visit_scope
      ? graph.frame?.canvas.items.get(graphNodeId(context.input))
      : undefined;
    const supplier = input?.arrivals?.find((a) => a.step.offer === path?.inputOffer);
    const inputPath =
      (direction === "up" && path?.label) ||
      (supplier && (input?.arrivals?.length ?? 0) > 1
        ? "Through " + supplier.label
        : input?.visitLabel);
    const label = context
      ? [context.provider.label + " with " + context.input.label, inputPath]
          .filter(Boolean)
          .join(" · ")
      : level
        ? `${section.title}, ${group.title}`
        : group.title;
    const adding = graph.operation(direction, scope);
    const removing = graph.operation(action, scope);
    const error =
      adding?.status === "failed"
        ? adding.error
        : removing?.status === "failed"
          ? removing.error
          : undefined;
    const some = group.rows.some(
      (row) =>
        !!row.connector &&
        !("choice" in row && row.choice.kind === "access" && row.choice.comparison),
    );
    const missing = group.rows.some(
      (row) =>
        "choice" in row &&
        !row.connector &&
        !(row.choice.kind === "access" && row.choice.comparison),
    );
    const canRemove =
      complete &&
      some &&
      ((choices.length > 0 &&
        choices.every(
          (choice) => choice.kind === "access" && choice.route.kind !== "reference",
        )) ||
        graph.canCollapse(action, scope));
    return (
      <section
        key={key}
        aria-label={single && !level ? undefined : label}
        className={
          !grouped
            ? undefined
            : level
              ? "progression-graph__level"
              : "progression-graph__branch-rows"
        }
        data-group-key={grouped ? key : undefined}
        data-group-section={group.key}
        tabIndex={!grouped && group.kind === "direct_options" ? -1 : undefined}
      >
        {grouped && error && (
          <GraphActionError
            error={error}
            onReload={onReload}
            reloadLabel={reloadLabel}
          />
        )}
        <ProgressionInspectorGroup
          label={label}
          title={group.title}
          subject={
            context && (
              <ContributionSubject
                facts={inputPath ? [inputPath] : undefined}
                record={
                  group.kind === "contributes_to" ? context.provider : context.input
                }
              />
            )
          }
          grouped={grouped}
          open={open}
          total={complete && !sameScope && !singleMember ? total : undefined}
          rowCount={
            complete && !sameScope && !singleMember ? display.length : undefined
          }
          shown={shown}
          drawLabel={
            direction === "down" && isCollection(graph.activeTarget, graph.context)
              ? "Draw members"
              : undefined
          }
          toggle={() => graph.setDisclosure(key, !open)}
          highlight={(active) => setHighlightKey(active ? key : undefined)}
          draw={
            complete && missing && ((!duplicate?.draw && !singleMember) || adding)
              ? {
                  operation: adding,
                  run: (e) =>
                    operate(selected, direction, e.currentTarget, undefined, scope),
                }
              : undefined
          }
          remove={
            canRemove && (!duplicate?.remove || removing)
              ? {
                  operation: removing,
                  run: (e) =>
                    operate(selected, action, e.currentTarget, undefined, scope),
                }
              : undefined
          }
        >
          {!level && introduction}
          {(!level || context) && group.notes?.map((note) => <p key={note}>{note}</p>)}
          {group.selectionLevel != null && (
            <strong>Level {group.selectionLevel}</strong>
          )}
          {context &&
            (direction === "up" || group.kind === "contributes_to") &&
            first &&
            "choice" in first &&
            first.choice.kind === "access" && (
              <DecisionHeading
                context={context}
                route={first.choice.route}
                guidance={
                  direction === "up" ? context.input_label : context.input_condition
                }
              />
            )}
          {ordinaryGrants && (
            <ProgressionGrants
              grants={ordinaryGrants}
              schedules={{
                isOpen: (id) => graph.disclosures?.get(id) === true,
                setOpen: graph.setDisclosure,
              }}
            />
          )}
          {inputs.map((child, index) => (
            <div key={child.key} className="progression-graph__decision">
              {start && child.headingKey !== inputs[index - 1]?.headingKey && (
                <DecisionHeading context={child.contribution} route={child.route} />
              )}
              {renderGroup(child, true)}
            </div>
          ))}
          {group.rows.length > 0 &&
            (levels.length ? (
              levels.map((child) => renderGroup(child, true))
            ) : (
              <InspectionRows
                rows={
                  inputs.length
                    ? display.filter(
                        (row) =>
                          !(
                            "choice" in row &&
                            row.choice.kind === "access" &&
                            row.choice.contribution
                          ),
                      )
                    : display
                }
                group={
                  grouped ||
                  group.declaredGrants ||
                  group.grants ||
                  group.notes?.length ||
                  group.kind === "providers" ||
                  group.kind === "native_ancestry" ||
                  group.kind === "selectable"
                    ? group
                    : undefined
                }
                groupState={
                  direction === "up" && !group.declaredGrants && !context
                    ? {
                        scope: key,
                        expanded: [...(graph.disclosures ?? [])]
                          .filter(([, open]) => open)
                          .map(([id]) => id),
                        setExpanded: graph.setDisclosure,
                        partial: !complete,
                      }
                    : undefined
                }
                direction={direction}
                {...rowHandlers}
              />
            ))}
          {group.casting && (
            <ProgressionCasting
              schedule={group.casting}
              schedules={{
                isOpen: (id) => graph.disclosures?.get(id) === true,
                setOpen: graph.setDisclosure,
              }}
            />
          )}
        </ProgressionInspectorGroup>
      </section>
    );
  }
}

export function highlightGroup(
  groups: Record<GraphDirection, InspectorSection[]>,
  selected: string,
  key: string,
) {
  const edges = new Set<string>(),
    nodes = new Set<string>();
  for (const direction of ["up", "down"] as const) {
    for (const section of groups[direction]) {
      const group = [
        section,
        ...levelSections(section),
        ...contributionSections(section),
      ].find((item) => JSON.stringify([selected, direction, item.key]) === key);
      if (!group) continue;
      for (const row of group.rows) {
        if (!row.connector) continue;
        edges.add(row.connector);
        if (
          "choice" in row &&
          row.choice.kind === "access" &&
          row.choice.contribution
        ) {
          const { source, target, contribution } = row.choice;
          for (const [from, to, leg] of contributionSegments(
            source,
            target,
            contribution,
          )) {
            edges.add(contributionEdgeId(from, to, leg));
            nodes.add(from);
            nodes.add(to);
          }
        }
        const node = inspectorRowNode(row, direction);
        if (node) nodes.add(node);
      }
    }
  }
  return { nodes, edges };
}

function MemberTitlePath({
  arrival,
  owner,
  member,
  generation,
  label,
  expected,
}: {
  arrival: Arrival;
  owner: Exclude<ProgressionTarget, { kind: "record" }>;
  member: string;
  generation: string;
  label: string;
  expected: ProgressionTarget;
}) {
  const query = useQuery(choiceMembersQuery(owner, generation, [member], arrival.step));
  const entry = query.data?.entries[0];
  if (query.isPending) return <span role="status">Loading {arrival.label}…</span>;
  const candidates = entry?.actions?.filter(
    (action) =>
      action.subject.kind === expected.kind &&
      (action.subject.kind === "record"
        ? action.subject.record_key === member
        : expected.kind !== "record" && action.subject.key === expected.key),
  );
  const destination = candidates?.length === 1 ? candidates[0] : undefined;
  const target = destination
    ? linkedTarget(destination)
    : entry &&
        !entry.actions?.length &&
        expected.kind === "record" &&
        !expected.visit_scope
      ? expected
      : undefined;
  if (!target)
    return (
      <Button type="link" size="small" onClick={() => void query.refetch()}>
        Retry {arrival.label}
      </Button>
    );
  return (
    <ProgressionSubjectLink
      subject={target}
      label={label}
      mode="graph"
      openOptions={!!destination && opensOptions(destination)}
    >
      {arrival.label}
    </ProgressionSubjectLink>
  );
}

function InspectionRows({
  generation,
  ambiguous,
  currentOffer,
  rows,
  groupState,
  group,
  direction,
  subject,
  tracedMember,
  visibleNotes,
  onOperate,
  inspectableNode,
  onFollow,
  onDetails,
  onReference,
  operationFor,
}: {
  generation: string;
  ambiguous?: readonly Arrival[];
  currentOffer?: string;
  rows: InspectorRow[];
  group?: InspectorSection;
  groupState?: GroupState;
  direction: GraphDirection;
  subject: GraphItem;
  tracedMember?: string;
  visibleNotes: ReadonlySet<string>;
  onOperate: (row: InspectedChoice, action: GraphAction, trigger: HTMLElement) => void;
  inspectableNode: (row: InspectorRow, direction: GraphDirection) => string | undefined;
  onFollow: (id: string, trigger: HTMLElement, path?: GraphPath) => void;
  onDetails: (
    row: InspectorRow,
    direction: GraphDirection,
    trigger: HTMLElement,
  ) => void;
  onReference: (event: MouseEvent<HTMLElement>, record: RecordNavigationView) => void;
  operationFor: (choice: GraphChoice) => Operation | undefined;
}) {
  const roles = new Set<string>();
  const firstAlternate = new Map<string, string>();
  const shown = conditionRows(rows, (row) =>
    "choice" in row && row.choice.kind === "dependent"
      ? row.choice.conditionKey
      : undefined,
  ).map(({ row, first, key }) => ({
    row,
    role: (() => {
      if (!("choice" in row && row.choice.kind === "access" && row.choice.contribution))
        return;
      const context = row.choice.contribution;
      const role = memberRoleKey(context, row.choice.route);
      if (roles.has(role)) return;
      roles.add(role);
      return [context.member_label, context.restriction].filter(Boolean).join(" · ");
    })(),
    heading:
      first && key && "choice" in row && row.choice.kind === "dependent"
        ? row.choice.requirementLabel
        : undefined,
    display: inspectorRowPresentation(row, subject, direction, group),
  }));
  for (const { row, display } of shown)
    if (
      "choice" in row &&
      row.choice.kind === "access" &&
      row.choice.alternate &&
      row.choice.read &&
      !firstAlternate.has(row.choice.read.record_key)
    )
      firstAlternate.set(row.choice.read.record_key, display.id);
  const repeats = new Map<string, (readonly string[])[]>();
  if (direction === "up")
    for (const { display } of shown) {
      const group = repeats.get(display.label) ?? [];
      group.push(display.facts);
      repeats.set(display.label, group);
    }
  const captionFor = recordCaptions(
    shown.map(({ display }) => display),
    subject,
  );
  return (
    <ProgressionAccessRows
      className="progression-graph__rows"
      items={shown}
      state={groupState}
      rowKey={({ display }) => display.id}
      describe={({ row, display }) => ({
        label: display.label,
        routes:
          "choice" in row ? row.occurrences?.map((choice) => choice.route) : undefined,
        identity: display.identity,
        route:
          "choice" in row && row.choice.kind === "access"
            ? row.choice.route
            : undefined,
      })}
      renderRow={(item, onFocus, subgroup) => {
        const { row, display } = item;
        const known = "choice" in row ? undefined : row;
        const choice = "choice" in row ? row.choice : undefined;
        const { id, label, level, facts, description, navigation, hasDetails } =
          display;
        const selector =
          choice?.kind === "access" ? accessSelector(choice.route) : undefined;
        const owner =
          selector && subgroup?.dedications?.get(selector.dedication)?.[0] === item
            ? selector.dedication_title
            : undefined;
        const caption = captionFor(display, subgroup?.mixedKinds);
        const shared =
          subgroup?.level != null && choice?.kind === "access"
            ? levelGroupFacts(choice.route, display.comparison)
            : undefined;
        const comparison =
          shared || subgroup?.dedications ? undefined : display.comparison;
        const access = choice?.kind === "access" ? choice : undefined;
        const supplier = access?.supplier?.choice;
        const current = !!currentOffer && currentOffer === supplier?.step?.offer;
        const cap =
          supplier?.offer_maximum != null
            ? "Up to level " + supplier.offer_maximum
            : undefined;
        const summary = comparison
          ? []
          : choice?.kind === "access" &&
              ((direction === "up" &&
                (choice.action?.role === "provider" ||
                  choice.action?.role === "decision" ||
                  choice.action?.role === "pool")) ||
                (direction === "down" && choice.action?.role === "pool"))
            ? (shared ?? facts).filter(
                (note) =>
                  !visibleNotes.has(note) &&
                  note !== cap &&
                  note !== supplier?.step?.pool_title,
              )
            : (shared ?? facts);
        const actionTarget = caption?.disambiguates
          ? label + " (" + caption.text + ")"
          : label;
        const connection = row.connector;
        const via = "choice" in row ? row.via : undefined;
        const node = connection || via ? inspectableNode(row, direction) : undefined;
        const contribution = choice?.kind === "access" && choice.contribution;
        // A contributor can also grant the very same record independently.
        const origin =
          contribution && group?.kind === "contributes_to"
            ? contribution.provider.label
            : group?.kind === "fixed_grants" &&
                choice?.kind === "access" &&
                "mechanism" in choice.route &&
                choice.route.award?.receipt.spell
              ? group.title
              : undefined;
        const path = access?.route.path;
        const peers = repeats.get(label);
        const distinct =
          peers && peers.length > 1
            ? facts.find(
                (note) => peers.filter((other) => other.includes(note)).length === 1,
              )
            : undefined;
        const qualifier =
          supplier?.step?.pool_title || cap
            ? [supplier?.step?.pool_title && supplier.title, cap]
                .filter(Boolean)
                .join(" · ")
            : access?.alternate
              ? access.action?.title
              : direction === "up" && contribution
                ? path?.label
                : distinct;
        const actionLabel = [
          origin ? actionTarget + " via " + origin : actionTarget,
          qualifier,
        ]
          .filter(Boolean)
          .join(" · ");
        const titleTarget =
          display.target &&
          (access?.action ||
            access?.contribution ||
            access?.route.path?.answer ||
            display.target.kind !== "record" ||
            display.target.visit_scope)
            ? display.target
            : undefined;
        const member = direction === "down" && subject.step && path?.answer;
        const variants =
          direction === "up" && "choice" in row && row.occurrences
            ? row.occurrences
            : access?.variants;
        const routes =
          ambiguous &&
          !member &&
          variants?.flatMap((route) => {
            if (route.kind !== "access" || !route.action) return [];
            const proof = route.route.path?.evidence;
            const via = ambiguous.find(
              (a) => a.step.offer === (proof?.predecessor ?? proof?.step.offer),
            );
            return via ? [{ ...via, target: linkedTarget(route.action) }] : [];
          });
        const alternatives = member
          ? ambiguous
          : routes && new Set(routes.map((a) => subjectId(a.target))).size > 1
            ? [...new Map(routes.map((a) => [a.step.offer, a])).values()]
            : undefined;
        const operation = choice && operationFor(choice);
        const action = node
          ? "Follow"
          : operation?.status === "failed"
            ? "Retry drawing"
            : "Draw";
        return (
          <li
            key={id}
            onFocusCapture={onFocus}
            aria-current={
              direction === "down" && tracedMember && path?.answer === tracedMember
                ? "true"
                : undefined
            }
            data-inspector-row={id}
            data-contribution-route={
              choice?.kind === "access" && choice.contribution
                ? choice.route.id
                : undefined
            }
            data-choice-kind={choice?.kind}
            data-drawn={node ? "" : undefined}
          >
            {item.role && <div className="record-progression__meta">{item.role}</div>}
            {item.heading && <strong>{item.heading}</strong>}
            {access?.alternate &&
              navigation &&
              firstAlternate.get(navigation.record_key) === id && (
                <div className="progression-graph__choice-heading">
                  <strong>{label}</strong>
                  <ReadRecord navigation={navigation} label={"Read " + label} />
                </div>
              )}
            {owner && <strong className="progression-dedication">{owner}</strong>}
            <div className="progression-graph__choice-heading">
              <ProgressionRelationshipIdentity
                className="progression-graph__choice-label"
                actions={
                  titleTarget &&
                  !access?.alternate &&
                  navigation && (
                    <ReadRecord navigation={navigation} label={"Read " + label} />
                  )
                }
                title={
                  titleTarget && alternatives ? (
                    <GraphPathChooser
                      opener={display.id}
                      content={alternatives.map((arrival) =>
                        member && arrival.target.kind !== "record" ? (
                          <MemberTitlePath
                            key={arrival.step.offer}
                            arrival={arrival}
                            owner={arrival.target}
                            member={member}
                            generation={generation}
                            label={label}
                            expected={titleTarget}
                          />
                        ) : (
                          <ProgressionSubjectLink
                            key={arrival.step.offer}
                            subject={arrival.target}
                            mode="graph"
                            label={label}
                            openOptions={
                              direction === "down" &&
                              !!access?.action &&
                              opensOptions(access.action)
                            }
                          >
                            {arrival.label}
                          </ProgressionSubjectLink>
                        ),
                      )}
                    >
                      <Button
                        size="small"
                        type="link"
                        data-progression-path-trigger={display.id}
                        aria-label={qualifier ? actionLabel : undefined}
                      >
                        {access?.alternate
                          ? (access.action?.title ?? qualifier ?? label)
                          : label}
                      </Button>
                    </GraphPathChooser>
                  ) : titleTarget ? (
                    <ProgressionSubjectLink
                      subject={titleTarget}
                      openOptions={
                        direction === "down" &&
                        !!access?.action &&
                        opensOptions(access.action)
                      }
                      mode="graph"
                      label={label}
                      accessibleLabel={qualifier ? actionLabel : undefined}
                    >
                      {access?.alternate
                        ? (access.action?.title ?? qualifier ?? label)
                        : label}
                    </ProgressionSubjectLink>
                  ) : navigation ? (
                    <AtlasLink
                      {...recordDestination({
                        recordKey: navigation.record_key,
                        selection: navigation,
                      })}
                      onClick={(event) => onReference(event, navigation)}
                    >
                      {label}
                    </AtlasLink>
                  ) : (
                    label
                  )
                }
                comparison={
                  comparison && {
                    ...comparison,
                    role: selector
                      ? comparison.role + " through " + selector.dedication_title
                      : comparison.role,
                  }
                }
                level={level}
                optionCount={display.optionCount}
                facts={caption ? [caption.text, ...summary] : summary}
                metadata={
                  choice?.kind === "dependent" && choice.conditionKey
                    ? choice.alternative
                      ? "Alternative prerequisite"
                      : undefined
                    : description
                }
              >
                {access?.supplier?.via && (
                  <div className="record-progression__meta">
                    Through <SourceRecord node={access.supplier.via} />
                  </div>
                )}
                {access?.supplier?.through && (
                  <div className="record-progression__meta">
                    Through{" "}
                    <ProgressionSubjectLink
                      mode="graph"
                      label={access.supplier.through.title}
                      subject={linkedTarget(access.supplier.through)}
                    >
                      {access.supplier.through.title}
                    </ProgressionSubjectLink>
                  </div>
                )}
                {supplier &&
                  (current || cap || supplier.step?.pool_title) &&
                  !access?.comparison && (
                    <div
                      className="record-progression__meta"
                      aria-current={current || undefined}
                    >
                      {[
                        current && "Current path",
                        (cap || supplier.step?.pool_title) && qualifier,
                      ]
                        .filter(Boolean)
                        .join(" · ")}
                    </div>
                  )}
                {direction === "up" &&
                  (access?.action?.role === "decision" ||
                    access?.action?.role === "pool") &&
                  access.item.optionCount != null && (
                    <div className="record-progression__meta">
                      {access.item.optionCount}{" "}
                      {access.item.optionCount === 1 ? "option" : "options"}
                    </div>
                  )}
                {access?.comparison && (
                  <div className="record-progression__meta">
                    {access.comparison.label}
                    {cap && " · " + cap}
                    {access.comparison.optionCount != null
                      ? " · " + access.comparison.optionCount + " options"
                      : ""}
                  </div>
                )}
                {choice?.distinction && (
                  <div className="record-progression__meta">{choice.distinction}</div>
                )}
                {choice?.kind === "access" && choice.route.kind !== "build_link" && (
                  <SpellPoolLink route={choice.route} />
                )}
              </ProgressionRelationshipIdentity>
              {(node || (choice && !connection)) && (
                <InlineIconButton
                  className="progression-graph__choice-navigation"
                  label={
                    !node && access?.comparison
                      ? action +
                        " " +
                        actionLabel +
                        " and " +
                        access.comparison.label +
                        (access.comparison.optionCount != null
                          ? " (" + access.comparison.optionCount + " options)"
                          : "")
                      : `${action} ${actionLabel} in graph`
                  }
                  title={`${action} in graph`}
                  icon={
                    node ? (
                      <LocateFixed aria-hidden="true" />
                    ) : (
                      <Plus aria-hidden="true" />
                    )
                  }
                  loading={
                    operation?.status === "pending"
                      ? { delay: loadingFeedbackDelay }
                      : false
                  }
                  onClick={(event) => {
                    if (node) onFollow(node, event.currentTarget, path);
                    else if ("choice" in row)
                      onOperate(row, direction, event.currentTarget);
                  }}
                />
              )}
              {choice && connection && (
                <InlineIconButton
                  label={"Remove " + actionLabel + " from graph"}
                  title="Remove this connection"
                  icon={<Minus aria-hidden="true" />}
                  onClick={(event) => {
                    if ("choice" in row)
                      onOperate(
                        row,
                        direction === "up" ? "collapse-up" : "collapse-down",
                        event.currentTarget,
                      );
                  }}
                />
              )}
              {((connection && !node) || hasDetails) && (
                <InlineIconButton
                  className="progression-graph__choice-info"
                  label={`Details for ${actionLabel}`}
                  title="Connection details"
                  icon={<Info aria-hidden="true" />}
                  onClick={(event) => onDetails(row, direction, event.currentTarget)}
                />
              )}
            </div>
            {"choice" in row && !connection && !via && (
              <AdditionalInputs row={row} direction={direction} />
            )}
            {via && choice && (
              <div className="progression-graph__indirect">
                <span>Via {via}</span>
                <Button
                  type="link"
                  size="small"
                  data-inspector-action="direct"
                  aria-label={`${connection ? "Remove" : "Draw"} direct line for ${actionLabel}`}
                  loading={
                    operation?.status === "pending"
                      ? { delay: loadingFeedbackDelay }
                      : false
                  }
                  onClick={(event) => {
                    if ("choice" in row)
                      onOperate(
                        row,
                        connection ? "unpin" : direction,
                        event.currentTarget,
                      );
                  }}
                >
                  {connection ? "Remove direct line" : "Draw direct line"}
                </Button>
              </div>
            )}
            {direction === "down" && choice?.kind === "access" && (
              <OptionConditions
                choices={("choice" in row && row.occurrences) || [choice]}
                onReference={onReference}
              />
            )}
            {known && known.inputs.length > 0 && (
              <InspectionRows
                generation={generation}
                ambiguous={ambiguous}
                visibleNotes={visibleNotes}
                rows={known.inputs}
                direction={direction}
                subject={subject}
                onOperate={onOperate}
                inspectableNode={inspectableNode}
                onFollow={onFollow}
                onDetails={onDetails}
                onReference={onReference}
                operationFor={operationFor}
              />
            )}
            {choice?.kind === "prerequisite" &&
              requirementChildren(choice.clause).length > 0 && (
                <AccessRequirements
                  requirements={requirementChildren(choice.clause)}
                  onReference={onReference}
                />
              )}
            {operation?.status === "failed" && (
              <GraphActionError error={operation.error} />
            )}
          </li>
        );
      }}
    />
  );
}

function OptionConditions({
  choices,
  onReference,
}: {
  choices: readonly Extract<GraphChoice, { kind: "access" }>[];
  onReference: (event: MouseEvent<HTMLElement>, record: RecordNavigationView) => void;
}) {
  // Use the conditions for this specific route. Option requirements alone
  // can include a prerequisite which the current provider already fulfills.
  return choices.map(({ route, id }) => {
    if (!("mechanism" in route)) return null;
    const facts = qualificationDetails(route, "outgoing");
    if (!facts?.additional.length) return null;
    return (
      <div className="progression-graph__condition" key={id}>
        {choices.length > 1 && <span>{route.label} · </span>}
        <span>Also requires</span> ·{" "}
        {requirementPhrase(facts.additional, ({ label, navigation, link_suffix }) =>
          navigation ? (
            <>
              <AtlasLink
                className="atlas-inline-link"
                {...recordDestination({
                  recordKey: navigation.record_key,
                  selection: navigation,
                })}
                onClick={(event) => onReference(event, navigation)}
              >
                {label}
              </AtlasLink>
              {link_suffix}
            </>
          ) : (
            label + (link_suffix ?? "")
          ),
        )}
      </div>
    );
  });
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

export function DirectionSection({
  title,
  controlLabel,
  hasRows,
  sectionKey,
  grouped,
  expandAll,
  bulkOperation,
  direction,
  branch,
  inspection,
  count,
  retry,
  collapsible,
  operation,
  operate,
  onReload,
  reloadLabel,
  children,
}: {
  title: string;
  controlLabel?: string;
  hasRows: boolean;
  sectionKey?: string;
  grouped: boolean;
  expandAll: boolean;
  bulkOperation?: Operation;
  direction: GraphDirection;
  branch?: BranchStatus;
  inspection?: BranchInspection;
  count?: number;
  retry: () => void;
  collapsible: boolean;
  operation?: Operation;
  operate: (action: GraphAction, trigger: HTMLElement) => void;
  onReload?: () => void;
  reloadLabel?: string;
  children: ReactNode;
}) {
  const status = bulkOperation?.status ?? branch?.status;
  const directionLabel =
    controlLabel ?? (direction === "up" ? "prerequisites" : downstreamConnections);
  const fold = direction === "up" ? "collapse-up" : "collapse-down";
  const error =
    bulkOperation?.status === "failed"
      ? bulkOperation.error
      : branch?.status === "failed"
        ? branch.error
        : operation?.status === "failed"
          ? operation.error
          : undefined;
  const canExpand =
    expandAll || status === "ready" || status === "pending" || status === "failed";
  const hasContent =
    hasRows || canExpand || collapsible || operation || inspection?.error;
  if (!hasContent && !inspection?.pending && status !== "checking") return null;
  return (
    <section
      className="progression-graph__requirements"
      aria-label={title}
      data-inspector-direction={direction}
      data-group-section={sectionKey}
      tabIndex={-1}
    >
      {!grouped && hasContent && (
        <div className="progression-graph__section-heading">
          <h5>
            {title}
            {!inspection?.pending &&
              !inspection?.error &&
              count != null &&
              count > 0 && <span className="progression-graph__meta"> ({count})</span>}
          </h5>
          <div className="progression-graph__section-actions">
            {canExpand && (
              <Button
                type="text"
                size="small"
                title={status === "failed" ? "Retry" : "Draw all " + directionLabel}
                icon={<Plus size={16} />}
                data-expand={direction}
                aria-label={
                  status === "failed"
                    ? `Retry ${directionLabel}`
                    : `Draw ${directionLabel} on graph`
                }
                loading={status === "pending" ? { delay: loadingFeedbackDelay } : false}
                onClick={(event) => operate(direction, event.currentTarget)}
              />
            )}
            {(collapsible || operation) && (
              <Button
                type="text"
                size="small"
                title={"Remove " + directionLabel + " from graph"}
                icon={<Minus size={16} />}
                data-collapse={direction}
                aria-label={`Remove ${directionLabel} from graph`}
                loading={
                  operation?.status === "pending"
                    ? { delay: loadingFeedbackDelay }
                    : false
                }
                onClick={(event) => operate(fold, event.currentTarget)}
              />
            )}
          </div>
        </div>
      )}
      {inspection?.pending && (
        <LoadingStatus
          className="progression-graph__meta"
          label={`Checking ${directionLabel}…`}
        />
      )}
      {error && (
        <GraphActionError error={error} onReload={onReload} reloadLabel={reloadLabel} />
      )}
      {children}
      {inspection?.error && (
        <div className="progression-graph__retry">
          <GraphActionError
            error={inspection.error}
            onReload={onReload}
            reloadLabel={reloadLabel}
          />
          <Button type="link" size="small" onClick={retry}>
            Retry {directionLabel}
          </Button>
        </div>
      )}
    </section>
  );
}
