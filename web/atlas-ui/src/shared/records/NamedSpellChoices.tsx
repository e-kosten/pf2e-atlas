import type { ProgressionAccessEntryView as Entry } from "../../generated/atlas";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { ReadRecord } from "./ProgressionRelationship";
import { useAccessPages } from "./useRecordProgressionPages";
import { rootNavigation } from "./useReferenceReading";
import { LoadingStatus } from "../ui/LoadingStatus";
import { Button } from "antd";

export function isNamedSpellChoice(entry: Entry) {
  const award = entry.routes[0]?.award;
  return (
    entry.routes.length === 1 &&
    !!award?.spell_budget &&
    !!award.spell_group &&
    !!award.spell_selection &&
    !entry.actions?.length
  );
}
type Props = { entries: Entry[]; generation: string; pages: string };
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
        entries={[...result.entries.filter(isNamedSpellChoice), ...props.entries]}
      />
    </>
  );
}

function Choices({ entries, pages }: Props) {
  const groups = new Map<string, Entry[]>();
  const award = (entry: Entry) => entry.routes[0].award!;
  for (const e of entries) {
    const key = award(e).spell_budget!;
    const group = groups.get(key) ?? [];
    group.push(e);
    groups.set(key, group);
  }
  const rows = [...groups.values()].sort(
    ([a], [b]) =>
      (award(a).timing.earliest_level ?? 0) - (award(b).timing.earliest_level ?? 0) ||
      Number(award(b).spell_selection?.rank.kind === "cantrip") -
        Number(award(a).spell_selection?.rank.kind === "cantrip"),
  );
  const note = award(entries[0]).spell_group_note;
  const shared = note && entries.every((e) => award(e).spell_group_note === note);
  const extended = entries.some((e) => award(e).spell_selection?.extension);
  return (
    <div className="named-spells" data-progression-pages={pages}>
      {shared && <p>{note}</p>}
      {extended && (
        <div className="named-spells__legend">
          <span>Base curriculum</span>
          <span data-extension>Additional options</span>
        </div>
      )}
      {rows.map((group) => (
        <div className="named-spells__row" key={award(group[0]).spell_budget}>
          <div>
            <strong>{award(group[0]).spell_group}</strong>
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
                {e.qualifications?.map((term) => (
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
