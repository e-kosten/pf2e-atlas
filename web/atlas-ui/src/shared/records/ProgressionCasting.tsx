import { Collapse } from "antd";
import type { ClassCastingView } from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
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
      <Collapse
        size="small"
        activeKey={expanded ? [key] : []}
        onChange={(keys) => schedules.setOpen(key, keys.includes(key))}
        destroyOnHidden
        items={[
          {
            key,
            label: <strong>Daily cantrips and spell slots</strong>,
            children: (
              <>
                {tables.map((table, index) => (
                  <div key={table.label} className="progression-casting__track">
                    <div className="reference-profile__advancement-heading">
                      <strong>{table.label}</strong>
                      {index === 0 && (
                        <ClassRecordLink
                          navigation={{ ...source, field: null, passage: null }}
                          landing={source}
                          onReference={open}
                        >
                          Class table
                        </ClassRecordLink>
                      )}
                    </div>
                    <GrantTable
                      scrollable
                      table={table}
                      routes={new Map()}
                      schedules={schedules}
                    />
                  </div>
                ))}
                {notes.length > 0 && (
                  <div className="progression-casting__notes">
                    {notes.map(({ rule, text }) => (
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
                  </div>
                )}
              </>
            ),
          },
        ]}
      />
    </div>
  );
}
