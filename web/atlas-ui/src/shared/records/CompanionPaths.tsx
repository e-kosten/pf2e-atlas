import { Fragment, type MouseEvent } from "react";
import type {
  CompanionEdgeView,
  CompanionOptionView,
  CompanionRouteView,
  CompanionProviderView,
  RecordNavigationView,
} from "../../generated/atlas";
import { ReadRecord, ProgressionReadLink } from "./ProgressionRelationship";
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
  onReference?: ReadHandler;
}) {
  return (
    <>
      <ProgressionSubjectLink
        subject={{ kind: "record", record_key: navigation.record_key }}
        label={label}
      >
        {label}
      </ProgressionSubjectLink>
      {onReference ? (
        <ProgressionReadLink
          navigation={navigation}
          label={`Read ${label}`}
          onClick={(event) => onReference(event, navigation)}
        />
      ) : (
        <ReadRecord navigation={navigation} label={`Read ${label}`} />
      )}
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

// Only combine sibling choices with the same complete path before the choice
// and the same terminal grant. Keep restrictions on the individual options.
function groupPaths(routes: CompanionRouteView[]) {
  const groups = new Map<
    string,
    {
      steps: CompanionOptionView[];
      choices: CompanionOptionView[];
      route: CompanionRouteView;
    }
  >();
  for (const route of routes) {
    const { steps, terminal, special } = route;
    const last = steps[steps.length - 1];
    const choice =
      !special && terminal.kind === "grant" && last?.incoming?.kind === "choice"
        ? last
        : undefined;
    const prefix = choice ? steps.slice(0, -1) : steps;
    const key = JSON.stringify([prefix, !!choice, terminal, special]);
    const group = groups.get(key) ?? { steps: prefix, choices: [], route };
    if (choice) group.choices.push(choice);
    groups.set(key, group);
  }
  return [...groups.entries()];
}

function Step({
  step,
  onReference,
}: {
  step: CompanionOptionView;
  onReference?: ReadHandler;
}) {
  const { navigation, level, title, label } = step;
  return (
    <>
      <OptionLink navigation={navigation} label={title} onReference={onReference} />
      {level != null && level > 0 && (
        <span className="record-progression__companion-level"> (level {level})</span>
      )}
      {label && <span className="record-progression__companion-meta"> · {label}</span>}
    </>
  );
}

// The provider is the heading (List) or the selected endpoint (Graph).
export function CompanionPaths({
  provider,
  onReference,
}: {
  provider: CompanionProviderView;
  onReference?: ReadHandler;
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
          {groupPaths(routes).map(
            ([
              id,
              {
                steps,
                choices,
                route: { terminal, special },
              },
            ]) => (
              <li key={id}>
                {special && <strong>Special access · </strong>}
                {steps.map((step) => (
                  <Fragment key={step.navigation.record_key}>
                    {step.incoming && (
                      <span className="record-progression__companion-meta">
                        {" "}
                        → {edgeLabel(step.incoming)}{" "}
                      </span>
                    )}
                    <Step step={step} onReference={onReference} />
                  </Fragment>
                ))}
                {choices.length > 1 ? (
                  <>
                    <div>Choose one to gain this option</div>
                    <ul>
                      {choices.map((choice) => (
                        <li key={choice.navigation.record_key}>
                          <Step step={choice} onReference={onReference} />
                        </li>
                      ))}
                    </ul>
                  </>
                ) : (
                  <>
                    {choices.length === 1 && (
                      <>
                        {" "}
                        → choose <Step step={choices[0]} onReference={onReference} />
                      </>
                    )}
                    <span className="record-progression__companion-meta">
                      {" "}
                      → {edgeLabel(terminal, true)}
                    </span>
                  </>
                )}
              </li>
            ),
          )}
        </ul>
      )}
    </>
  );
}
