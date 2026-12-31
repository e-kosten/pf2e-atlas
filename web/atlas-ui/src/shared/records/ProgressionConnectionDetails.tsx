import { requirementChildren } from "./progressionRequirements";
import { Button } from "antd";
import { LocateFixed } from "lucide-react";
import {
  useEffect,
  useEffectEvent,
  useRef,
  type MouseEvent,
  type RefObject,
  type ReactNode,
} from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import type {
  ProgressionRequirementView,
  RecordNavigationView,
} from "../../generated/atlas";
import { LoadingStatus } from "../ui/LoadingStatus";
import { CompanionContext } from "./CompanionContext";
import { ProgressionEntryEvidence } from "./ProgressionEntryEvidence";
import { ProgressionError } from "./ProgressionError";
import { graphSubject } from "./progressionGraphModel";
import type { ConnectionExplanation } from "./progressionGraphInspection";
import {
  accessRouteNotes,
  declarationRows,
  ancestryPoolNotes,
  progressionLevelFacts,
  routeLevel,
  distinctPrintedLevel,
  qualificationDetails,
} from "./progressionAccessPresentation";
import { isScheduledMember } from "./progressionGraphModel";
import { accessLabel, namedSpellAward } from "./progressionGraphPresentation";
import { ProgressionRelationshipIdentity } from "./ProgressionRelationship";
import { ContributionSubject, DecisionHeading } from "./ProgressionContributions";
import {
  connectionRuleLink,
  distinctRuleLinks,
  ruleLinkKey,
  ruleLinkReading,
} from "./progressionRuleLinks";

type ReferenceHandler = (
  event: MouseEvent<HTMLElement>,
  record: RecordNavigationView,
  landing?: RecordNavigationView,
) => void;

export function ProgressionConnectionDetails({
  explanation,
  heading,
  scroller,
  pending,
  error,
  retry,
  close,
  onScroll,
  outsideBranch,
  onSelectEndpoint,
  rule,
  actions,
  onReference,
}: {
  explanation: ConnectionExplanation;
  heading: RefObject<HTMLHeadingElement | null>;
  scroller: RefObject<HTMLDivElement | null>;
  pending: boolean;
  error?: Error;
  retry: () => void;
  close: () => void;
  onScroll: () => void;
  outsideBranch?: (id: string) => boolean;
  onSelectEndpoint: (id: string) => void;
  rule?: ReactNode;
  actions?: ReactNode;
  onReference: ReferenceHandler;
}) {
  const { from, to, label } = explanation;
  const surface = useRef<HTMLElement>(null);
  const dismiss = useEffectEvent(close);
  useEffect(() => {
    const panel = surface.current;
    if (!panel) return;
    function onKeyDown(event: KeyboardEvent) {
      if (event.key !== "Escape" || event.defaultPrevented || event.isComposing) return;
      event.preventDefault();
      event.stopPropagation();
      dismiss();
    }
    panel.addEventListener("keydown", onKeyDown);
    return () => panel.removeEventListener("keydown", onKeyDown);
  }, []);
  return (
    <section
      className="progression-graph__connection-layer"
      role="complementary"
      aria-label="Selected graph connection"
      data-progression-inspector-layer="connection"
      ref={surface}
    >
      <div className="progression-graph__connection-heading">
        <div>
          <h4 ref={heading} tabIndex={-1} aria-label={explanation.accessibleLabel}>
            {from.label} <span aria-hidden="true">→</span> {to.label}
          </h4>
          <span className="progression-graph__meta">{label}</span>
        </div>
        <Button
          type="text"
          size="small"
          aria-label="Back to graph entry"
          onClick={close}
        >
          Back
        </Button>
      </div>
      <div className="progression-graph__sections" ref={scroller} onScroll={onScroll}>
        {(from.id || to.id) && (
          <div
            className="progression-graph__endpoint-actions"
            role="group"
            aria-label="Locate endpoints"
          >
            {[from, to].map(({ id, label: endpoint }) =>
              id ? (
                <Button
                  key={id}
                  type="text"
                  size="small"
                  aria-label={
                    outsideBranch?.(id)
                      ? `Show ${endpoint} in full graph`
                      : `Locate ${endpoint} in graph`
                  }
                  icon={<LocateFixed size={14} aria-hidden="true" />}
                  onClick={() => onSelectEndpoint(id)}
                >
                  {outsideBranch?.(id) ? `Show ${endpoint} in full graph` : endpoint}
                </Button>
              ) : null,
            )}
          </div>
        )}
        <ConnectionFacts
          explanation={explanation}
          onReference={onReference}
          rule={rule}
        />
        {actions}
        {pending && <LoadingStatus label="Loading connection details…" />}
        {error && <ProgressionError error={error} retry={retry} />}
      </div>
    </section>
  );
}

export function ConnectionFacts({
  explanation,
  onReference,
  rule,
  preview = false,
}: {
  preview?: boolean;
  explanation: ConnectionExplanation;
  onReference: ReferenceHandler;
  rule?: ReactNode;
}) {
  const {
    from,
    to,
    supplierFacts,
    requirements,
    targetLevel,
    prerequisite,
    prerequisiteSource,
  } = explanation;
  const routes = supplierFacts?.length
    ? explanation.routes.filter(
        (route) => route.kind !== "build_link" || route.role !== "provider",
      )
    : explanation.routes;
  const suppliers = new Set(routes.flatMap((r) => r.path?.evidence?.label ?? []));
  const routeLinks = routes.map(connectionRuleLink);
  const unreadRuleLinks = new Set(
    distinctRuleLinks(routeLinks, from.navigation, to.navigation).map(ruleLinkKey),
  );
  const showTargetLevel =
    prerequisite &&
    targetLevel != null &&
    routes.some((route) => route.kind === "offer" && routeLevel(route) === targetLevel);
  return (
    <>
      {explanation.contributions?.length && (
        <div className="progression-graph__connection-fact progression-graph__decision">
          <ContributionSubject record={explanation.contributions[0].context.provider} />
          <DecisionHeading
            context={explanation.contributions[0].context}
            route={explanation.contributions[0].route}
            guidance={null}
          />
          <div className="progression-graph__contribution">
            <ContributionSubject record={explanation.contributions[0].context.input} />
            <span className="record-progression__meta">
              {explanation.contributions[0].context.input_label}
            </span>
          </div>
        </div>
      )}
      {prerequisiteSource && (
        <div className="progression-graph__connection-fact">
          <AtlasLink
            {...recordDestination({
              recordKey: prerequisiteSource.record_key,
              selection: prerequisiteSource,
            })}
            onClick={(event) => onReference(event, prerequisiteSource)}
          >
            Read {to.label}
          </AtlasLink>
        </div>
      )}
      {showTargetLevel && (
        <div className="progression-graph__connection-fact progression-graph__meta">
          {to.label} · Level {targetLevel}
        </div>
      )}
      {explanation.qualifier && (
        <p className="progression-graph__connection-fact">{explanation.qualifier}</p>
      )}
      {supplierFacts?.map((fact) => (
        <div key={fact} className="progression-graph__connection-fact">
          {fact}
        </div>
      ))}
      {rule}
      {(routes.length > 0 || (!rule && !!requirements?.length)) && (
        <div className="progression-graph__requirements">
          {routes.length > 0 && (
            <ul className="progression-graph__rows progression-graph__connection-routes">
              {declarationRows(routes).map(({ route, count }) => {
                const contribution = explanation.contributions?.find(
                  (draw) => draw.route.id === route.id,
                );
                const result = contribution?.result;
                const subject = result && graphSubject(result);
                const memberFacts =
                  contribution &&
                  [
                    contribution.context.member_label,
                    contribution.context.restriction,
                  ].filter((value): value is string => !!value);
                const provider =
                  "companion_provider" in route ? route.companion_provider : undefined;
                const ruleLink = connectionRuleLink(route);
                const reading =
                  ruleLink && unreadRuleLinks.delete(ruleLinkKey(ruleLink))
                    ? ruleLinkReading(ruleLink)
                    : undefined;
                const sharedOffer = prerequisite && route.kind === "offer";
                const occurrence = "mechanism" in route ? route : undefined;
                const level = routeLevel(route);
                const printed = distinctPrintedLevel(route);
                const details = occurrence && qualificationDetails(occurrence, "edge");
                const { source, additional = [], independent = [] } = details ?? {};
                const description =
                  sharedOffer && (level == null || level === targetLevel)
                    ? route.label
                    : accessLabel(route);
                const showPrintedLevel =
                  !sharedOffer || !showTargetLevel || printed !== targetLevel;
                return (
                  <li
                    key={route.path?.id ?? route.id}
                    data-inspector-row={route.path?.id ?? route.id}
                  >
                    {suppliers.size > 1 && route.path?.evidence?.label && (
                      <div className="record-progression__meta">
                        Through {route.path.evidence.label}
                      </div>
                    )}
                    {contribution ? (
                      result && subject ? (
                        <ContributionSubject
                          record={{
                            label: result.label,
                            navigation: result.navigation,
                            subject,
                          }}
                          facts={memberFacts}
                        />
                      ) : (
                        <ProgressionRelationshipIdentity
                          title={<strong>{result?.label ?? description}</strong>}
                          facts={memberFacts}
                        />
                      )
                    ) : provider ? (
                      <>
                        {provider.level != null && (
                          <div className="progression-graph__meta">
                            Level {provider.level}
                          </div>
                        )}
                        <CompanionContext
                          provider={provider}
                          onReference={onReference}
                        />
                      </>
                    ) : (
                      <ProgressionRelationshipIdentity
                        title={<strong>{description}</strong>}
                        facts={[
                          ...(count > 1 ? [count + " declarations"] : []),
                          ...(route.label === description ||
                          namedSpellAward(route) ||
                          route.kind === "effect" ||
                          (preview && route.kind === "declared_grant")
                            ? []
                            : [route.label]),
                          ...progressionLevelFacts(route, {
                            printed: showPrintedLevel ? printed : null,
                          }),
                        ]}
                      />
                    )}
                    {!contribution &&
                      [...accessRouteNotes(route), ...ancestryPoolNotes(route)].map(
                        (note, index) => (
                          <div className="progression-graph__meta" key={index}>
                            {note}
                          </div>
                        ),
                      )}
                    {details && (
                      <>
                        <ProgressionEntryEvidence
                          qualification={details.qualification}
                          onReference={onReference}
                        />
                        {additional.length > 0 && (
                          <>
                            <div className="progression-graph__meta">Also requires</div>
                            <AccessRequirements
                              requirements={additional}
                              onReference={onReference}
                            />
                          </>
                        )}
                        {independent.length > 0 && (
                          <>
                            <div className="progression-graph__meta">
                              Without assuming normal entry
                            </div>
                            <AccessRequirements
                              requirements={independent}
                              onReference={onReference}
                            />
                          </>
                        )}
                        {details.notes.map((note, index) => (
                          <div className="progression-graph__meta" key={index}>
                            {note}
                          </div>
                        ))}
                        {source && (
                          <AtlasLink
                            className="progression-graph__connection-source"
                            {...recordDestination({
                              recordKey: source.record_key,
                              selection: source,
                            })}
                            onClick={(event) => onReference(event, source)}
                          >
                            Read requirements rule
                          </AtlasLink>
                        )}
                      </>
                    )}
                    {ruleLink && reading && (
                      <AtlasLink
                        className="progression-graph__connection-source"
                        {...recordDestination({
                          recordKey: ruleLink.navigation.record_key,
                          ...reading,
                        })}
                        onClick={(event) =>
                          onReference(event, reading.selection, reading.landing)
                        }
                      >
                        {ruleLink.label}
                      </AtlasLink>
                    )}
                  </li>
                );
              })}
            </ul>
          )}
          {!rule &&
            !!requirements?.length &&
            (prerequisite || routes.length === 0 || routes.some(isScheduledMember)) && (
              <section className="progression-graph__connection-requirements">
                <h5>Prerequisites for {to.label}</h5>
                <AccessRequirements
                  requirements={requirements}
                  bookmarkPaths
                  onReference={onReference}
                />
              </section>
            )}
        </div>
      )}
    </>
  );
}

function containsInput(item: ProgressionRequirementView, path: string): boolean {
  return (
    item.path === path ||
    requirementChildren(item).some((child) => containsInput(child, path))
  );
}

export function AccessRequirements({
  requirements,
  bookmarkPaths = false,
  selectedPath,
  onReference,
}: {
  requirements: readonly ProgressionRequirementView[];
  bookmarkPaths?: boolean;
  selectedPath?: string;
  onReference: ReferenceHandler;
}) {
  return (
    <ul className="progression-graph__rows">
      {requirements.map((item) => {
        const { path, navigation, label, link_suffix } = item;
        const children = item.label_is_summary ? [] : requirementChildren(item);
        return (
          <li
            key={path}
            aria-current={
              (selectedPath &&
                (item.label_is_summary
                  ? containsInput(item, selectedPath)
                  : path === selectedPath)) ||
              undefined
            }
            data-inspector-row={
              bookmarkPaths ? JSON.stringify(["requirement", path]) : undefined
            }
          >
            {navigation ? (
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
            ) : (
              label
            )}
            {link_suffix}
            {!!children.length && (
              <AccessRequirements
                selectedPath={selectedPath}
                requirements={children}
                bookmarkPaths={bookmarkPaths}
                onReference={onReference}
              />
            )}
          </li>
        );
      })}
    </ul>
  );
}
