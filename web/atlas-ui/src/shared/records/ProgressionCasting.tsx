import type { ClassCastingView } from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
import { ProgressionDisclosure } from "./ProgressionRelationship";
import { GrantTable, type ScheduleState } from "./ProgressionOutcomes";
import { ClassRecordLink } from "./ReferenceProfiles";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { rootNavigation } from "./useReferenceReading";

export function ProgressionCasting({
  schedule,
  schedules,
  onReference,
}: {
  schedule: ClassCastingView;
  schedules: ScheduleState;
  onReference?: RecordReferenceHandler;
}) {
  const inherited = useReferenceRecordNavigation();
  const open = onReference ?? inherited;
  const { feature, source, tables, notes } = schedule;
  const key = JSON.stringify(["casting", feature.record_key]);
  const expanded = schedules.isOpen(key);
  return (
    <div className="progression-grant progression-casting">
      <ProgressionDisclosure
        label="Daily cantrips and spell slots"
        open={expanded}
        onOpenChange={(next) => schedules.setOpen(key, next)}
      >
        {expanded && (
          <div className="reference-profile__class-links">
            <ClassRecordLink
              navigation={{ ...source, field: null, passage: null }}
              landing={source}
              onReference={open}
            >
              Class table
            </ClassRecordLink>
          </div>
        )}
        {expanded &&
          notes.map(({ rule, text }) => (
            <p key={rule.record_key}>
              {text}{" "}
              <ClassRecordLink
                navigation={rootNavigation(rule.record_key)}
                onReference={open}
              >
                {rule.title}
              </ClassRecordLink>
            </p>
          ))}
        {expanded &&
          tables.map((table) => (
            <div key={table.label} className="progression-casting__track">
              <strong>{table.label}</strong>
              <GrantTable
                scrollable
                table={table}
                routes={new Map()}
                schedules={schedules}
              />
            </div>
          ))}
      </ProgressionDisclosure>
    </div>
  );
}
