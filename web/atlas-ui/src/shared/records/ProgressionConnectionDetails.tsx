import { Button } from "antd";
import { LocateFixed } from "lucide-react";
import {
  useEffect,
  useEffectEvent,
  useRef,
  type MouseEvent,
  type RefObject,
} from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { recordDestination } from "../../app/destinations";
import type {
  ProgressionPathAccessView,
  ProgressionRequirementView,
  RecordNavigationView,
} from "../../generated/atlas";
import { LoadingStatus } from "../ui/LoadingStatus";
import { ProgressionError } from "./ProgressionError";
import { accessLabel } from "./progressionGraphPresentation";

type Endpoint = { label: string; id?: string };
type ReferenceHandler = (
  event: MouseEvent<HTMLElement>,
  record: RecordNavigationView,
) => void;

export type ConnectionExplanation = {
  from: Endpoint;
  to: Endpoint;
  label: string;
  accessibleLabel?: string;
  routes: readonly ProgressionPathAccessView[];
  requirements?: readonly ProgressionRequirementView[];
  targetLevel?: number;
  prerequisite?: boolean;
  qualifier?: string;
};

export function ProgressionConnectionDetails({
  explanation,
  heading,
  scroller,
  pending,
  error,
  retry,
  close,
  onScroll,
  onSelectEndpoint,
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
  onSelectEndpoint: (id: string) => void;
  onReference: ReferenceHandler;
}) {
  const { from, to, label, routes, requirements, targetLevel, prerequisite } =
    explanation;
  const showTargetLevel =
    prerequisite &&
    targetLevel != null &&
    routes.some((route) => route.kind === "offer" && route.level === targetLevel);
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
        <Button type="text" size="small" aria-label="Close connection" onClick={close}>
          Close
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
                  aria-label={`Locate ${endpoint} in graph`}
                  icon={<LocateFixed size={14} aria-hidden="true" />}
                  onClick={() => onSelectEndpoint(id)}
                >
                  {endpoint}
                </Button>
              ) : null,
            )}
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
        {(routes.length > 0 || Boolean(requirements?.length)) && (
          <div className="progression-graph__requirements">
            {routes.length > 0 && (
              <ul className="progression-graph__rows progression-graph__connection-routes">
                {routes.map((route) => {
                  const sharedOffer = prerequisite && route.kind === "offer";
                  const description =
                    sharedOffer && (route.level == null || route.level === targetLevel)
                      ? route.label
                      : accessLabel(route);
                  return (
                    <li key={route.id} data-inspector-row={route.id}>
                      <strong>{description}</strong>
                      {route.label !== description && (
                        <div className="progression-graph__meta">{route.label}</div>
                      )}
                      {route.feat_level != null &&
                        (!sharedOffer ||
                          !showTargetLevel ||
                          route.feat_level !== targetLevel) && (
                          <div className="progression-graph__meta">
                            Printed level {route.feat_level}
                          </div>
                        )}
                      {route.selector_level != null && (
                        <div className="progression-graph__meta">
                          Selector level {route.selector_level}
                        </div>
                      )}
                      {route.notes?.map((note, index) => (
                        <div className="progression-graph__meta" key={index}>
                          {note}
                        </div>
                      ))}
                      {route.evidence && (
                        <AtlasLink
                          className="progression-graph__connection-source"
                          {...recordDestination({
                            recordKey: route.evidence.record_key,
                            selection: route.evidence,
                          })}
                          onClick={(event) => onReference(event, route.evidence!)}
                        >
                          Source
                        </AtlasLink>
                      )}
                      {route.additional_evidence?.map((evidence) => (
                        <AtlasLink
                          key={JSON.stringify(evidence)}
                          className="progression-graph__connection-source"
                          {...recordDestination({
                            recordKey: evidence.record_key,
                            selection: { ...evidence, field: null },
                          })}
                          onClick={(event) =>
                            onReference(event, { ...evidence, field: null })
                          }
                        >
                          Feat trait
                        </AtlasLink>
                      ))}
                    </li>
                  );
                })}
              </ul>
            )}
            {!!requirements?.length && (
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
        {pending && <LoadingStatus label="Loading connection details…" />}
        {error && <ProgressionError error={error} retry={retry} />}
      </div>
    </section>
  );
}

export function AccessRequirements({
  requirements,
  bookmarkPaths = false,
  onReference,
}: {
  requirements: readonly ProgressionRequirementView[];
  bookmarkPaths?: boolean;
  onReference: ReferenceHandler;
}) {
  return (
    <ul className="progression-graph__rows">
      {requirements.map(({ path, navigation, label, link_suffix, children }) => (
        <li
          key={path}
          data-inspector-row={
            bookmarkPaths ? JSON.stringify(["requirement", path]) : undefined
          }
        >
          {navigation ? (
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
          )}
          {link_suffix}
          {!!children.length && (
            <AccessRequirements
              requirements={children}
              bookmarkPaths={bookmarkPaths}
              onReference={onReference}
            />
          )}
        </li>
      ))}
    </ul>
  );
}
