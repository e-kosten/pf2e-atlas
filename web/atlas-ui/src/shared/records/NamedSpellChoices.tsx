import type { ProgressionAccessEntryView as Entry } from "../../generated/atlas";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { routeLevelFact } from "./progressionAccessPresentation";
import { ReadRecord } from "./ProgressionRelationship";
import { useAccessPages } from "./useRecordProgressionPages";
import { rootNavigation } from "./useReferenceReading";
import { LoadingStatus } from "../ui/LoadingStatus";
import { Button } from "antd";

function isNamedSpellChoice(entry: Entry) {
  const award = entry.routes[0]?.award;
  return (
    entry.routes.length === 1 &&
    !!award?.spell_group &&
    ((!!award.spell_budget && !!award.spell_selection) ||
      (!award.spell_budget && !award.spell_selection && simpleGrant(entry))) &&
    !entry.actions?.length
  );
}

function simpleGrant(entry: Entry) {
  const route = entry.routes[0];
  return (
    !entry.context.length &&
    route.qualification?.route_requirements.kind === "covered" &&
    !route.notes?.some((note) => note !== route.award?.spell_group_note)
  );
}

// A fixed-grant page belongs to one provider. Keep its automatic spells
// beside choices of the same kind, without sharing the choice allowance.
export function namedSpellEntries(entries: readonly Entry[]) {
  const grouped = new Set(entries.filter(isNamedSpellChoice));
  const choices = new Set<string>();
  for (const entry of grouped) {
    const award = entry.routes[0].award!;
    const spell = award.receipt.spell;
    if (spell?.kind === "rule" && award.spell_selection?.pool.kind === "named")
      choices.add(spell.rule.change.kind);
  }
  if (!choices.size) return grouped;
  for (const entry of entries) {
    const award = entry.routes[0]?.award;
    const spell = award?.receipt.spell;
    if (
      spell?.kind === "rule" &&
      choices.has(spell.rule.change.kind) &&
      award?.receipt.role === "automatic" &&
      !award.receipt.contributor &&
      !award.condition &&
      entry.routes.length === 1 &&
      !entry.actions?.length &&
      simpleGrant(entry)
    )
      grouped.add(entry);
  }
  return grouped;
}

type Props = { complete: boolean; entries: Entry[]; generation: string; pages: string };
export function NamedSpellChoices(props: Props) {
  const owners = new Set(
    props.entries.flatMap((entry) => {
      const selection = entry.routes[0].award?.spell_selection;
      return selection?.extension ? [selection.owner] : [];
    }),
  );
  const [owner] = owners;
  return owners.size === 1 ? (
    <ExtendedChoices {...props} owner={owner} />
  ) : (
    <Choices {...props} />
  );
}

function ExtendedChoices({ owner, ...props }: Props & { owner: string }) {
  const result = useAccessPages(
    rootNavigation(owner),
    { generation: props.generation },
    { kind: "access", access_pool: "fixed_grants" },
  );
  return (
    <>
      <ProgressionSubjectLink
        label="View base curriculum"
        subject={{ kind: "record", record_key: owner }}
      >
        View base curriculum
      </ProgressionSubjectLink>
      {result.query.isPending && <LoadingStatus label="Checking shared choices…" />}
      {result.query.error && (
        <div role="alert">
          Base choices unavailable.{" "}
          <Button onClick={() => void result.retry()}>Retry</Button>
        </div>
      )}
      <Choices
        {...props}
        complete={
          props.complete && result.loaded && !result.partial && !result.query.error
        }
        entries={
          result.loaded && !result.partial && !result.query.error
            ? [...result.entries.filter(isNamedSpellChoice), ...props.entries]
            : props.entries
        }
      />
    </>
  );
}

function Choices({ entries, pages, complete }: Props) {
  const groups = new Map<string, Entry[]>();
  function isCantrip(entry: Entry) {
    const award = entry.routes[0].award!;
    const spell = award.receipt.spell;
    return (
      award.spell_selection?.rank.kind === "cantrip" ||
      (spell?.kind === "rule" && spell.rule.listed_rank.kind === "cantrip")
    );
  }
  const award = (entry: Entry) => entry.routes[0].award!;
  for (const e of entries) {
    // Only declared selections share a budget. Fixed awards share a display
    // row only for the same provider, effect, qualification and timing.
    const { award: grant } = e.routes[0];
    const key = grant!.spell_budget ?? grant!.spell_display_group ?? e.routes[0].id;
    const group = groups.get(key) ?? [];
    group.push(e);
    groups.set(key, group);
  }
  for (const group of groups.values()) {
    if (award(group[0]).spell_selection?.pool.kind === "named")
      group.sort((a, b) => a.title.localeCompare(b.title));
  }
  const mixed = entries.some((entry) => !award(entry).spell_group);
  function caption(entry: Entry) {
    const route = entry.routes[0];
    return (
      award(entry).spell_group ??
      [route.label, routeLevelFact(route)].filter(Boolean).join(" · ")
    );
  }
  const rows = [...groups.values()].sort(
    ([a], [b]) =>
      (award(a).timing.earliest_level ?? 0) - (award(b).timing.earliest_level ?? 0) ||
      Number(isCantrip(b)) - Number(isCantrip(a)) ||
      (mixed
        ? Number(!!award(a).spell_selection) - Number(!!award(b).spell_selection)
        : 0),
  );
  // A common allowance does not imply identical restrictions for its members.
  const conditions = (entry: Entry) =>
    award(entry).spell_selection?.pool.kind === "named"
      ? (entry.routes[0].notes ?? [])
      : [];
  const common = !complete
    ? []
    : conditions(entries[0]).filter((term) =>
        entries.every((entry) => conditions(entry).includes(term)),
      );
  const note = award(entries[0]).spell_group_note;
  const shared =
    complete && note && entries.every((e) => award(e).spell_group_note === note);
  const extended = entries.some((e) => award(e).spell_selection?.extension);
  return (
    <div
      className="named-spells"
      data-stacked={rows.length === 1 || mixed || undefined}
      data-progression-pages={pages}
    >
      {shared && <p>{note}</p>}
      {common.map((term) => (
        <p key={term}>{term}</p>
      ))}
      {extended && (
        <div className="named-spells__legend">
          <span>Base curriculum</span>
          <span data-extension>Additional options</span>
        </div>
      )}
      {rows.map((group) => (
        <div
          className="named-spells__row"
          key={award(group[0]).spell_budget ?? group[0].id}
        >
          <div>
            <strong>{caption(group[0])}</strong>
            {!shared && <small>{award(group[0]).spell_group_note}</small>}
          </div>
          <div>
            {group.map((e) => (
              <span
                key={e.id}
                data-extension={award(e).spell_selection?.extension || undefined}
              >
                <ProgressionSubjectLink
                  label={e.title}
                  subject={{ kind: "record", record_key: e.navigation.record_key }}
                >
                  {e.title}
                </ProgressionSubjectLink>
                <ReadRecord navigation={e.navigation} label={"Read " + e.title} />
                {award(e).spell_selection?.extension && (
                  <small className="sr-only">Additional option</small>
                )}
                {[...new Set([...(e.qualifications ?? []), ...conditions(e)])]
                  .filter((term) => !common.includes(term))
                  .map((term) => (
                    <small key={term}>{term}</small>
                  ))}
              </span>
            ))}
          </div>
        </div>
      ))}
    </div>
  );
}
