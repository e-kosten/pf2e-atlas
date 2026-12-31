import { spellOnwardSummary } from "./progressionGraphPresentation";
import { Select } from "antd";
import type {
  ProgressionGraphPageView,
  ProgressionLinkView as Link,
  ClassCastingView,
} from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
import { ClassRecordLink } from "./ReferenceProfiles";
import { SpellBrowse } from "./SpellProgression";
import { useSpellInspection } from "./spellInspection";
import { spellChanges } from "./SpellChanges";
import { useGraphEdits } from "./progressionGraphEditContext";
import type { InspectorSection } from "./progressionGraphInspection";
import { isSpellAdvancement, type GraphItem } from "./progressionGraphModel";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { rootNavigation } from "./useReferenceReading";

function BrowseRanks({
  offers,
  generation,
  identity,
}: {
  offers: Link[];
  generation: string;
  identity: string;
}) {
  const [saved, select] = useSpellInspection<string>(identity);
  const active = offers.find((link) => link.step?.offer === saved) ?? offers[0];
  const rank = active.step!.spell!.graph!;
  return (
    <section
      className="progression-graph__requirements graph-spell-ranks"
      aria-label={rank.group}
    >
      <strong>{rank.group}</strong>
      {offers.length > 1 ? (
        <Select
          aria-label={"Browse " + rank.group.toLowerCase() + " by rank"}
          value={active.step!.offer}
          onChange={select}
          options={offers.map(({ step }) => {
            const g = step!.spell!.graph!;
            return {
              value: step!.offer,
              label: [g.label, g.timing].filter(Boolean).join(" · "),
            };
          })}
        />
      ) : (
        <div>{[rank.label, rank.timing].filter(Boolean).join(" · ")}</div>
      )}
      {rank.details.map((detail) => (
        <div key={detail}>{detail}</div>
      ))}
      <div>
        <SpellBrowse link={active} generation={generation} />
      </div>
      <div className="progression-graph__meta">
        {spellOnwardSummary(rank) ?? "No spells used in prerequisites"}.
      </div>
    </section>
  );
}

function Capacity({
  casting,
  onReference,
}: {
  casting: ClassCastingView;
  onReference: RecordReferenceHandler;
}) {
  return (
    <section
      className="progression-graph__requirements graph-spell-capacity"
      aria-label="Daily capacity"
    >
      <strong>Starting daily capacity</strong>
      {casting.tables.map(({ label, rows }, track) => (
        <div key={label}>
          {label} · Level {rows[0].cells[0].text}
          <div className="progression-graph__meta">
            {rows[0].cells
              .slice(1)
              .flatMap((cell, i) =>
                cell.text && cell.text !== "—" && cell.text !== "0"
                  ? [
                      cell.text +
                        (i === 0
                          ? cell.text === "1"
                            ? " cantrip"
                            : " cantrips"
                          : " rank-" +
                            casting.tracks[track].ranks[i - 1] +
                            (cell.text === "1" ? " slot" : " slots")),
                    ]
                  : [],
              )
              .join(" · ")}
          </div>
        </div>
      ))}
      <ClassRecordLink
        navigation={{ ...casting.source, field: null, passage: null }}
        landing={casting.source}
        onReference={onReference}
      >
        Class table
      </ClassRecordLink>
      {casting.notes.map((note) => (
        <p key={note.rule.record_key}>
          <ClassRecordLink
            navigation={rootNavigation(note.rule.record_key)}
            onReference={onReference}
          >
            {note.rule.title}
          </ClassRecordLink>
          {" · Level "}
          {note.from_level}
          {" · "}
          {note.text}
        </p>
      ))}
    </section>
  );
}

// Read inspector facts from the service pages, including ranks that have
// no drawable options and effects that do not lead to another subject.
export function GraphSpellFacts({
  pages = [],
  incoming,
  item,
  complete,
  onReference,
}: {
  pages?: ProgressionGraphPageView[];
  incoming: InspectorSection[];
  item: GraphItem;
  complete: boolean;
  onReference: RecordReferenceHandler;
}) {
  const { graph } = useGraphEdits();
  const offers = pages.flatMap(
    (p) => p.decisions?.choices?.filter((link) => link.step?.spell) ?? [],
  );
  const casting = pages.find((p) => p.casting)?.casting;
  const effects = pages.flatMap((p) =>
    p.links.filter(({ route }) => isSpellAdvancement(route)),
  );
  const { changes } = spellChanges(effects, offers, item.label, onReference, complete);
  const groups = new Map<string, Link[]>();
  for (const offer of offers) {
    const rank = offer.step?.spell?.graph;
    if (!rank) continue;
    const key = JSON.stringify([
      graph.generation,
      graph.selected,
      rank.group,
      offer.step!.provider,
    ]);
    const links = groups.get(key) ?? [];
    links.push(offer);
    groups.set(key, links);
  }
  const reverse = incoming.flatMap((group) =>
    group.rows.flatMap((row) =>
      "choice" in row &&
      row.choice.kind === "access" &&
      row.choice.action?.step?.spell?.graph &&
      !row.choice.supplier
        ? [row.choice.action]
        : [],
    ),
  );
  return (
    <>
      {Array.from(groups, ([key, links]) => (
        <BrowseRanks
          key={key}
          identity={key}
          offers={links}
          generation={graph.generation}
        />
      ))}
      {casting && <Capacity casting={casting} onReference={onReference} />}
      {changes && (
        <section
          className="progression-graph__requirements"
          aria-label="Spellcasting changes"
        >
          {changes}
        </section>
      )}
      {reverse.length > 0 && (
        <section className="progression-graph__requirements" aria-label="Spell sources">
          <strong>Spell sources</strong>
          {reverse.map((link) => {
            const rank = link.step!.spell!.graph!;
            return (
              <div className="graph-spell-source" key={link.witness}>
                <ProgressionSubjectLink
                  subject={{ kind: "record", record_key: link.step!.provider }}
                  label={rank.provider}
                  mode="graph"
                >
                  {rank.provider}
                </ProgressionSubjectLink>
                <div className="progression-graph__meta">
                  {rank.label} · {rank.timing}
                </div>
                {rank.details.map((text) => (
                  <div key={text}>{text}</div>
                ))}
                <SpellBrowse link={link} generation={graph.generation} />
              </div>
            );
          })}
        </section>
      )}
    </>
  );
}
