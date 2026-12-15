import { Fragment, type MouseEvent } from "react";
import type {
  CompanionEdgeView,
  CompanionProviderView,
  RecordNavigationView,
} from "../../generated/atlas";
import { ProgressionReadLink } from "./ProgressionRelationship";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";

type ReadHandler = (
  event: MouseEvent<HTMLElement>,
  record: RecordNavigationView,
) => void;

function OptionLink({
  navigation,
  label,
  onReference,
}: {
  navigation: RecordNavigationView;
  label: string;
  onReference: ReadHandler;
}) {
  return (
    <>
      <ProgressionSubjectLink
        subject={{ kind: "record", record_key: navigation.record_key }}
        label={label}
      >
        {label}
      </ProgressionSubjectLink>
      <ProgressionReadLink
        navigation={navigation}
        label={`Read ${label}`}
        onClick={(event) => onReference(event, navigation)}
      />
    </>
  );
}

function edgeLabel(edge: CompanionEdgeView, terminal = false) {
  switch (edge.kind) {
    case "grant":
      return terminal ? "grants this option" : "grants";
    case "choice":
      return terminal ? "choose this option" : "choose";
    case "special_choice":
      return `select as a level ${edge.level} class feat`;
  }
}

// The provider is the heading (List) or the selected endpoint (Graph).
export function CompanionPaths({
  provider,
  onReference,
}: {
  provider: CompanionProviderView;
  onReference: ReadHandler;
}) {
  const { record, routes } = provider;
  return (
    <>
      {(!!record.contexts?.length || record.label) && (
        <div className="record-progression__companion-meta">
          {record.contexts?.map(({ navigation, label }, index) => (
            <Fragment key={navigation?.record_key ?? label}>
              {index > 0 && ", "}
              {navigation ? (
                <OptionLink {...{ navigation, label, onReference }} />
              ) : (
                label
              )}
            </Fragment>
          ))}
          {record.contexts?.length && record.label ? " · " : null}
          {record.label}
        </div>
      )}
      {routes.length > 0 && (
        <ul className="record-progression__acquisition-routes">
          {routes.map(({ steps, terminal, special }) => (
            <li
              key={JSON.stringify([
                steps.map((step) => [step.navigation.record_key, step.incoming]),
                terminal,
              ])}
            >
              {special && <strong>Special access · </strong>}
              {steps.map(({ navigation, incoming, level, title, label }) => (
                <Fragment key={navigation.record_key}>
                  {incoming && (
                    <span className="record-progression__companion-meta">
                      {" "}
                      → {edgeLabel(incoming)}{" "}
                    </span>
                  )}
                  <OptionLink
                    navigation={navigation}
                    label={title}
                    onReference={onReference}
                  />
                  {level != null && level > 0 && (
                    <span className="record-progression__companion-level">
                      {" "}
                      (level {level})
                    </span>
                  )}
                  {label && (
                    <span className="record-progression__companion-meta">
                      {" "}
                      · {label}
                    </span>
                  )}
                </Fragment>
              ))}
              <span className="record-progression__companion-meta">
                {" "}
                → {edgeLabel(terminal, true)}
              </span>
            </li>
          ))}
        </ul>
      )}
    </>
  );
}
