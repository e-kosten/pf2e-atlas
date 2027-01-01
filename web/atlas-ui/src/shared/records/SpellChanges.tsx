import type { ReactNode } from "react";
import { milestone } from "./spellInspection";
import type {
  ProgressionGraphLinkView as Connection,
  ProgressionLinkView as Offer,
  SpellPlacement,
} from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
import { SpellListBrowse } from "./ProgressionOutcomes";
import { ReadRecord } from "./ProgressionRelationship";
import { ClassRecordLink } from "./ReferenceProfiles";

type Route = Extract<Connection["route"], { kind: "effect" }>;
type Change = {
  route: Route;
  placement: SpellPlacement;
  context: string;
  note: string;
  branch?: string;
  display?: NonNullable<Route["outcome"]["presentation"]["spell_display"]>;
  journal?: string;
};

// A triggered offer keeps its slot visible. Fold the local learning
// supplier only when the service has linked both exact occurrences.
function representedSources(entries: Connection[], offers: readonly Offer[]) {
  const addresses = new Map<string, Route>();
  const ambiguous = new Set<string>();
  for (const { route } of entries) {
    if (route.kind !== "effect" || !route.outcome.spell_address) continue;
    const address = route.outcome.spell_address;
    if (addresses.has(address)) ambiguous.add(address);
    addresses.set(address, route);
  }
  const offered = new Set<string>();
  for (const { step } of offers) {
    if (!step?.spell) continue;
    if (offered.has(step.spell.address)) ambiguous.add(step.spell.address);
    offered.add(step.spell.address);
  }
  const represented = new Set<string>();
  for (const { step } of offers) {
    const spell = step?.spell;
    if (!step || !spell || spell.via || ambiguous.has(spell.address)) continue;
    const trigger = addresses.get(spell.address);
    if (trigger?.evidence?.record_key !== step.provider) continue;
    const supplier = spell.trigger ? spell.supplier_address : spell.address;
    if (
      !supplier ||
      (spell.trigger && supplier === spell.address) ||
      ambiguous.has(supplier)
    )
      continue;
    const source = addresses.get(supplier);
    if (
      source?.evidence?.record_key === step.provider &&
      source.outcome.presentation.spell_placement?.kind === "acquisition" &&
      !source.outcome.spell_search &&
      !source.outcome.spell_input
    )
      represented.add(source.id);
  }
  return represented;
}

export function spellChanges(
  entries: Connection[],
  offers: readonly Offer[],
  source: string | undefined,
  onReference: RecordReferenceHandler,
  complete: boolean,
) {
  const others: Connection[] = [];
  const changes: Change[] = [];
  const represented = complete ? representedSources(entries, offers) : undefined;
  for (const entry of entries) {
    const { route } = entry;
    if (
      route.kind !== "effect" ||
      route.outcome.effect.kind !== "advancement" ||
      route.outcome.effect.value.kind !== "spell"
    ) {
      others.push(entry);
      continue;
    }
    const { spell_placement, spell_display } = route.outcome.presentation;
    const placement: SpellPlacement = spell_placement ?? { kind: "change" };
    if (placement.kind === "reference_only" || represented?.has(route.id)) continue;
    const stage = route.outcome.effect.value.value;
    const display = complete ? spell_display : undefined;
    const context = display?.context ?? route.id;
    const branch = display?.alternative ? (stage.tradition ?? undefined) : undefined;
    const journal = stage.journal?.heading;
    const note =
      route.notes?.filter((line) => line !== journal).join(" ") || route.label;
    const prior = changes[changes.length - 1];
    // Keep both timings verbatim, including any qualifications.
    if (
      complete &&
      !display?.alternative &&
      !prior?.display?.alternative &&
      placement.kind === "replacement" &&
      prior?.placement.kind === "replacement" &&
      route.evidence &&
      prior.context === context &&
      prior.route.level === route.level &&
      !route.outcome.spell_search &&
      !prior.route.outcome.spell_search
    ) {
      prior.note += " " + note;
    } else {
      changes.push({ route, placement, context, note, branch, display, journal });
    }
  }
  // A source with alternative traditions can give each branch the same
  // schedule. Render matching lines once while retaining each distinct
  // occurrence within the branch, each search and each source reading.
  const counts = new Map<string, Map<string, number>>();
  const lines = changes.filter(({ branch, display }) => {
    const key = display?.alternative;
    if (!branch || !key) return true;
    const seen = counts.get(key) ?? new Map<string, number>();
    const n = seen.get(branch) ?? 0;
    const keep = !Array.from(seen.values()).some((count) => count > n);
    seen.set(branch, n + 1);
    counts.set(key, seen);
    return keep;
  });
  const schedules = scheduleRows(lines);
  const render = (selection?: SlotSelection | "remaining") => (
    <SpellChanges
      changes={lines}
      schedules={schedules}
      selection={selection}
      source={source}
      onReference={onReference}
    />
  );
  return {
    others,
    changes: lines.length ? render() : null,
    slotSchedule:
      complete && matchesOffers(schedules, offers)
        ? {
            table: render,
            remaining: lines.some(({ placement }) => placement.kind !== "slot_schedule")
              ? render("remaining")
              : null,
          }
        : undefined,
    preparedOnly:
      lines.length > 0 &&
      lines.every(({ route }) => {
        const effect = route.outcome.effect;
        return (
          effect.kind === "advancement" &&
          effect.value.kind === "spell" &&
          effect.value.value.mode === "prepared"
        );
      }),
  };
}

type SlotSelection = {
  level: number | null;
  inspect: (level: number | null) => void;
  details: string;
};
export type SlotSchedule = {
  table: (selection: SlotSelection) => ReactNode;
  remaining: ReactNode;
};
type Milestone = Extract<SpellPlacement, { kind: "slot_schedule" }> & { route: Route };

// Only promote a complete table whose rows correspond to actual choices.
// A tradition change must leave every timing selectable.
function matchesOffers(schedules: Map<string, Milestone[]>, offers: readonly Offer[]) {
  const [rows] = schedules.values();
  if (schedules.size !== 1 || rows.length < 2 || rows.length > 5 || !offers.length)
    return false;
  const timings = new Set(rows.map(({ route }) => route.level ?? null));
  if (
    timings.size !== rows.length ||
    offers.some((link) => !timings.has(milestone(link)))
  )
    return false;
  const branches = new Set(offers.map((link) => link.step?.spell?.tradition_branch));
  return rows.every(
    ({ route }) =>
      route.outcome.spell_address &&
      offers.some(
        ({ step }) =>
          step?.provider === route.evidence?.record_key &&
          step?.spell?.trigger &&
          (step.spell.scheduled_level ?? null) === (route.level ?? null) &&
          step.spell.address === route.outcome.spell_address,
      ) &&
      Array.from(branches).every((branch) =>
        offers.some(
          (link) =>
            link.step?.spell?.trigger &&
            link.step.spell.tradition_branch === branch &&
            milestone(link) === (route.level ?? null),
        ),
      ),
  );
}
function scheduleRows(changes: Change[]) {
  const schedules = new Map<string, Milestone[]>();
  const rows = new Map<string, Milestone[]>();
  for (const { route, placement, display } of changes) {
    if (placement.kind !== "slot_schedule") continue;
    const key = display?.schedule ?? route.id;
    let group = schedules.get(key);
    if (!group) {
      group = [];
      schedules.set(key, group);
      rows.set(route.id, group);
    }
    group.push({ ...placement, route });
  }
  return rows;
}

function SpellChanges({
  changes,
  schedules,
  selection,
  source,
  onReference,
}: {
  changes: Change[];
  schedules: Map<string, Milestone[]>;
  selection?: SlotSelection | "remaining";
  source?: string;
  onReference: RecordReferenceHandler;
}) {
  const readings = new Map<string, string>();
  const searches = new Map<string, NonNullable<Route["outcome"]["spell_search"]>>();
  const shared = new Set<string>();
  // The selection limit immediately follows the repertoire choices, even
  // when the current level adds no ordinary spell.
  const ordered = [
    ...changes.filter(({ placement }) => placement.kind === "selection_term"),
    ...changes.filter(({ placement }) => placement.kind !== "selection_term"),
  ];
  for (const { route, context, display } of ordered) {
    if (route.evidence && !readings.has(context)) readings.set(context, route.id);
    const action = route.outcome.spell_search;
    const key = display?.search;
    if (action && key) {
      if (searches.has(key)) shared.add(key);
      searches.set(key, action);
    }
  }
  const sharedLabels = new Set(Array.from(shared, (key) => searches.get(key)?.label));
  const read = new Set(readings.values());
  // The short schedule is above the active offer. Keep other changes,
  // including later signature spells, below it. Both share one Read owner.
  const table = selection === "remaining" ? undefined : selection;
  const visible = selection
    ? ordered.filter(
        ({ placement }) => (placement.kind === "slot_schedule") === !!table,
      )
    : ordered;
  return (
    <div className="spell-changes">
      {!table &&
        Array.from(shared, (key) => (
          <p key={key}>
            <SpellListBrowse action={searches.get(key)} />
          </p>
        ))}
      {visible.map(({ route, placement, note, journal, display }) => {
        const reading = route.evidence && read.has(route.id) && (
          <>
            {journal && <span className="spell-key">{journal} </span>}
            <ReadRecord
              navigation={route.evidence}
              label={"Read " + (source ?? "source")}
            />
          </>
        );
        if (placement.kind === "slot_schedule") {
          const rows = schedules.get(route.id);
          return (
            rows && (
              <div className="spell-capacity" key={route.id}>
                {placement.terms.map((term) => (
                  <p key={term}>
                    {term}
                    {!journal && term === placement.terms[0] && <> {reading}</>}
                  </p>
                ))}
                <table className={table ? "spell-matrix" : undefined}>
                  <thead>
                    <tr>
                      <th scope="col">Level</th>
                      <th scope="col">
                        {placement.column}
                        {!journal && !placement.terms.length && <> {reading}</>}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map(({ timing, value, route: row }) => {
                      const level = row.level ?? null;
                      const current = table && table.level === level;
                      return (
                        <tr
                          key={row.id}
                          data-current={current}
                          onClick={table ? () => table.inspect(level) : undefined}
                        >
                          <th scope="row">
                            {table ? (
                              <button
                                type="button"
                                aria-pressed={current}
                                aria-controls={table.details}
                                aria-label={
                                  level == null ? timing : "Inspect level " + level
                                }
                              >
                                {timing}
                              </button>
                            ) : (
                              timing
                            )}
                          </th>
                          <td>{value}</td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
                {journal && reading}
              </div>
            )
          );
        }
        const search = route.outcome.spell_search;
        const activity =
          placement.kind === "independent_learning" && placement.activity;
        return (
          <p key={route.id}>
            {route.level != null && "Level " + route.level + " · "}
            {placement.kind === "independent_learning" && activity ? (
              <>
                <ClassRecordLink
                  navigation={activity.navigation}
                  onReference={onReference}
                >
                  {activity.title}
                </ClassRecordLink>
                {" · "}
                {placement.text}
              </>
            ) : placement.kind === "initial_pool" ? (
              placement.text
            ) : (
              note
            )}
            {search && !shared.has(display?.search ?? "") && (
              <>
                {" "}
                <SpellListBrowse action={search}>
                  {sharedLabels.has(search.label) ? (
                    <>
                      Search<span className="sr-only"> · {note}</span>
                    </>
                  ) : (
                    search.label
                  )}
                </SpellListBrowse>
              </>
            )}
            {reading && <> {reading}</>}
          </p>
        );
      })}
    </div>
  );
}
