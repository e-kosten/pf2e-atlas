import { Fragment, type MouseEvent } from "react";
import type { CompanionOptionView, RecordNavigationView } from "../../generated/atlas";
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

export function CompanionContext({
  provider: record,
  onReference,
}: {
  provider: CompanionOptionView;
  onReference?: ReadHandler;
}) {
  if (!record.contexts?.length && !record.label) return null;
  return (
    <div className="record-progression__companion-meta">
      {record.contexts?.map(({ navigation, label }, index) => (
        <Fragment key={navigation?.record_key ?? label}>
          {index > 0 && ", "}
          {navigation ? <OptionLink {...{ navigation, label, onReference }} /> : label}
        </Fragment>
      ))}
      {record.contexts?.length && record.label ? " · " : null}
      {record.label}
    </div>
  );
}
