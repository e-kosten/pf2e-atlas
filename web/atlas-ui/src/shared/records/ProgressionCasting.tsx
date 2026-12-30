import { Segmented } from "antd";
import type { ClassCastingView } from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
import { GrantTable, type ScheduleState } from "./ProgressionOutcomes";
import { ClassRecordLink } from "./ReferenceProfiles";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { rootNavigation } from "./useReferenceReading";

export function ProgressionCasting({
  showTable,
  schedule,
  schedules,
  onReference,
}: {
  showTable?: boolean;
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
      {!showTable && (
        <Segmented
          options={["Daily capacity", "All levels"]}
          value={expanded ? "All levels" : "Daily capacity"}
          onChange={(v) => schedules.setOpen(key, v === "All levels")}
        />
      )}
      {!expanded && !showTable ? (
        tables.map((table) => (
          <div key={table.label}>
            {table.label} ·{" "}
            {table.rows[0]?.cells
              .slice(1)
              .flatMap((cell, i) =>
                cell.text === "—" ? [] : [table.columns[i + 1] + " × " + cell.text],
              )
              .join(" · ")}
          </div>
        ))
      ) : (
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
      )}
    </div>
  );
}
