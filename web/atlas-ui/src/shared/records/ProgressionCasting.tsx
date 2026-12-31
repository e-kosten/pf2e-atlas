import { Button, Select } from "antd";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { useId, useRef, type ComponentRef, type ReactNode } from "react";
import type {
  ClassCastingView,
  ProgressionLinkView as Link,
} from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
import { ClassRecordLink } from "./ReferenceProfiles";
import { useReferenceRecordNavigation } from "./ReferenceHelp";
import { rootNavigation } from "./useReferenceReading";
import {
  atLevel,
  milestone,
  useScheduleLayout,
  useSpellInspection,
  type Inspection,
} from "./spellInspection";
import "./spellProgression.css";

function LevelPicker({
  levels,
  level,
  select,
  compact,
  acquisition,
}: {
  acquisition: boolean;
  compact: boolean;
  levels: (number | null)[];
  level: number | null;
  select: (level: number | null) => void;
}) {
  const index = levels.indexOf(level);
  const picker = useRef<ComponentRef<typeof Select>>(null);
  function step(button: HTMLElement, next: number) {
    if (
      !compact &&
      button.matches(":focus") &&
      (next === 0 || next === levels.length - 1)
    )
      picker.current?.focus({ preventScroll: true });
    select(levels[next]);
  }
  return (
    <div className="spell-levels spell-picker">
      <Button
        aria-label="Previous level"
        icon={<ChevronLeft size={16} />}
        disabled={index === 0}
        onClick={(e) => step(e.currentTarget, index - 1)}
      />
      <Select
        ref={picker}
        aria-label="Inspect level"
        value={index}
        onChange={(i) => select(levels[i])}
        options={levels.map((n, i) => ({
          value: i,
          label:
            n == null
              ? acquisition
                ? "On acquisition"
                : "Other timing"
              : "Level " + n,
        }))}
      />
      <Button
        aria-label="Next level"
        icon={<ChevronRight size={16} />}
        disabled={index === levels.length - 1}
        onClick={(e) => step(e.currentTarget, index + 1)}
      />
    </div>
  );
}

function newSpells(link: Link) {
  const spell = link.step!.spell!;
  const n = spell.picks;
  if (n == null) return spell.summary;
  if (isCantrip(link)) return n + (n === 1 ? " cantrip" : " cantrips");
  if (spell.rank_label == null) return spell.summary;
  const noun = n === 1 ? "spell" : "spells";
  if (hasRankRange(link)) return n + " " + noun + " of ranks " + spell.rank_label;
  return n + " rank-" + spell.rank_label + " " + noun;
}

function DailyTable({
  schedule,
  index,
  links,
  level,
  inspect,
  details,
}: {
  schedule: ClassCastingView;
  index: number;
  links: readonly Link[];
  level: number | null;
  inspect?: (n: number) => void;
  details: string;
}) {
  const table = schedule.tables[index],
    track = schedule.tracks[index];
  const offers = links.filter(
    (l) =>
      l.step?.spell?.schedule_track === track.track &&
      l.step.provider === schedule.feature.record_key,
  );
  const changes = !!inspect && offers.length > 0;
  const interactive = inspect && links.length > 0;
  const slots = track.ranks.length;
  return (
    <div className="spell-slots">
      <table aria-label={table.label}>
        <thead>
          <tr>
            <th rowSpan={2} scope="col">
              Level
            </th>
            {changes && (
              <th rowSpan={2} scope="col" className="spell-additions">
                New spells
              </th>
            )}
            <th colSpan={slots + 1} scope="colgroup">
              Daily capacity by rank
            </th>
          </tr>
          <tr>
            <th scope="col" aria-label={table.columns[1]}>
              Cantrips
            </th>
            {track.ranks.map((rank, i) => (
              <th scope="col" key={rank} aria-label={table.columns[i + 2]}>
                {rank}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {track.levels.map((row, i) => {
            const n = row.level;
            if (!inspect && n !== level) return null;
            const picks = atLevel(offers, n, schedule);
            const extra = schedule.notes.flatMap((note) =>
              note.addition?.level === n && note.addition.track === track.track
                ? [note.addition]
                : [],
            );
            const additions = [
              ...picks.map(newSpells),
              ...extra.map(
                (a) =>
                  a.count +
                  " rank-" +
                  a.rank +
                  (a.count === 1 ? " spell*" : " spells*"),
              ),
            ];
            const deltas = [row.cantrip_change, ...row.slot_changes];
            return (
              <tr
                key={n}
                data-current={!!interactive && level === n}
                onClick={interactive ? () => inspect(n) : undefined}
              >
                <th scope="row">
                  {interactive ? (
                    <button
                      type="button"
                      aria-pressed={level === n}
                      aria-controls={details}
                      aria-label={"Inspect level " + n}
                      aria-keyshortcuts="ArrowRight"
                      onKeyDown={(event) => {
                        if (event.key === "ArrowRight") {
                          event.preventDefault();
                          inspect(n);
                          document
                            .getElementById(details)
                            ?.querySelector("h4")
                            ?.focus();
                        }
                      }}
                    >
                      {n}
                    </button>
                  ) : (
                    n
                  )}
                </th>
                {changes && (
                  <td className="spell-additions">{additions.join(", ") || "—"}</td>
                )}
                {table.rows[i].cells.slice(1).map((cell, j) => {
                  const delta = deltas[j];
                  return (
                    <td
                      key={j}
                      data-change={delta > 0 ? "gain" : delta < 0 ? "loss" : undefined}
                      aria-label={
                        (cell.accessible_label ?? cell.text) +
                        (delta
                          ? ", " +
                            (delta > 0 ? "increase" : "decrease") +
                            " of " +
                            Math.abs(delta)
                          : "")
                      }
                    >
                      {cell.text === "—" ? (
                        <span className="spell-dash">·</span>
                      ) : (
                        cell.text
                      )}
                    </td>
                  );
                })}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

function hasRankRange(link: Link) {
  const effect = link.step?.spell?.source.effect;
  const rank = effect?.kind === "rule" && effect.rule.learned_rank;
  return rank && rank.kind === "through" && rank.maximum > 1;
}

export function compactSpellRank(link: Link) {
  if (isCantrip(link)) return "Cantrips";
  const label = link.step?.spell?.rank_label;
  return label && (hasRankRange(link) ? "Ranks " : "Rank ") + label;
}

function isCantrip(link: Link) {
  const effect = link.step?.spell?.source.effect;
  return effect?.kind === "rule" && effect.rule.learned_rank.kind === "cantrip";
}

type Detail = (
  link: Link,
  current: Inspection,
  change: (next: Inspection) => void,
) => ReactNode;

export function ProgressionCasting({
  schedule,
  links: alternatives = [],
  identity,
  compact = false,
  onReference,
  detail,
  changes,
  paths,
  reverse = false,
}: {
  schedule?: ClassCastingView | null;
  links?: readonly Link[];
  identity: string;
  compact?: boolean;
  onReference?: RecordReferenceHandler;
  detail?: Detail;
  changes?: ReactNode;
  paths?: Detail;
  reverse?: boolean;
}) {
  const inherited = useReferenceRecordNavigation(),
    open = onReference ?? inherited;
  const { root, wide, retain } = useScheduleLayout(compact || !schedule);
  const [saved, save] = useSpellInspection(identity);
  const branches = Array.from(
    new Set(alternatives.flatMap((l) => l.step?.spell?.tradition_branch ?? [])),
  ).sort();
  const branch =
    saved?.branch && branches.includes(saved.branch) ? saved.branch : branches[0];
  const links = alternatives.filter(
    (l) => !l.step?.spell?.tradition_branch || l.step.spell.tradition_branch === branch,
  );
  const id = useId();
  const levels = [
    ...new Set([
      ...(schedule?.tracks.flatMap((t) => t.levels.map((l) => l.level)) ?? []),
      ...links.map((l) => milestone(l, schedule)),
    ]),
  ];
  // Reverse lookups can arrive in address order. Keep an initial untimed
  // event (e.g. an archetype slot on acquisition) ahead of numbered levels.
  const unplaced = levels[0] === null ? -Infinity : Infinity;
  levels.sort((a, b) => (a ?? unplaced) - (b ?? unplaced));
  const level = saved && levels.includes(saved.level) ? saved.level : levels[0];
  const active = atLevel(links, level, schedule);
  const selected =
    active.find((l) => l.step?.offer === saved?.offer) ??
    active.find((l) => !isCantrip(l)) ??
    active[0];
  const current: Inspection = {
    ...(saved?.offer === selected?.step?.offer ? saved : {}),
    level,
    offer: selected?.step?.offer,
  };
  function change(next: Inspection) {
    retain();
    save({ branch, ...next });
  }
  function inspect(n: number | null) {
    if (n !== level) change({ level: n });
  }
  const cadence = [
    ...new Set(links.map((l) => l.step?.spell?.cadence).filter(Boolean)),
  ];
  const showMatrix = wide && !!schedule;
  const hasDetail = links.length > 0;
  const stacked = showMatrix && hasDetail;
  // Class alternatives can have identical counts, traditions and ranks.
  // Use the class names only if they distinguish every visible offer.
  const classes = active.map((link) => {
    const condition = link.step?.spell?.condition;
    if (
      condition?.kind !== "test" ||
      condition.value.kind !== "option" ||
      condition.value.family !== "class"
    )
      return;
    const name = condition.value.value;
    return name.charAt(0).toUpperCase() + name.slice(1);
  });
  const byClass = classes.every(Boolean) && new Set(classes).size === active.length;
  const choices = active.length > 1 && (
    <div className="spell-choices">
      {active.map((l, index) => {
        const s = l.step!.spell!;
        return (
          <Button
            key={l.step!.offer}
            size="small"
            aria-pressed={l === selected}
            onClick={() => change({ level, offer: l.step!.offer })}
          >
            {byClass
              ? classes[index]
              : isCantrip(l) && s.picks != null
                ? "Cantrips · " + s.picks
                : level === 1 &&
                    active.length === 2 &&
                    active.some(isCantrip) &&
                    s.picks != null &&
                    s.rank_label === "1"
                  ? "Rank 1 · " + s.picks
                  : s.summary}
          </Button>
        );
      })}
    </div>
  );
  const jump = (selector: string) => {
    const target = root.current?.querySelector<HTMLElement>(selector);
    target?.focus({ preventScroll: true });
    target?.scrollIntoView({ block: "center" });
  };
  const notes = (schedule?.notes ?? []).filter(
    (note) => showMatrix || (level != null && level >= note.from_level),
  );
  const noteView = (note: ClassCastingView["notes"][number]) => (
    <div key={note.rule.record_key} className="spell-footnote">
      <ClassRecordLink
        navigation={rootNavigation(note.rule.record_key)}
        onReference={open}
      >
        {note.rule.title}
      </ClassRecordLink>{" "}
      · {note.text}
    </div>
  );
  const exceptions = hasDetail
    ? notes.filter((note) => note.addition?.level === level)
    : [];
  const slots = schedule && (
    <>
      {schedule.tables.map((table, i) => (
        <section className="spell-track" key={schedule.tracks[i].track}>
          <div className="spell-line">
            <strong>{table.label}</strong>
            {stacked && i === 0 && (
              <Button
                className="spell-details-jump"
                size="small"
                type="link"
                onClick={() => jump(".spell-focus h4")}
              >
                Level details
              </Button>
            )}

            {i === 0 && (
              <ClassRecordLink
                navigation={{ ...schedule.source, field: null, passage: null }}
                onReference={open}
                landing={schedule.source}
              >
                Class table
              </ClassRecordLink>
            )}
          </div>
          <DailyTable
            schedule={schedule}
            index={i}
            links={links}
            level={level}
            inspect={showMatrix ? inspect : undefined}
            details={id}
          />
        </section>
      ))}
      {showMatrix && (
        <div className="spell-key">Highlighted totals show increases.</div>
      )}
      {notes.filter((note) => !exceptions.includes(note)).map(noteView)}
    </>
  );
  return (
    <div
      ref={root}
      data-spell-list={!compact || undefined}
      data-schedule-length={!compact ? levels.length : undefined}
      className={"spell-offer" + (schedule ? " progression-casting" : "")}
    >
      {branches.length > 1 && (
        <div className="spell-line">
          <strong>Explore a tradition</strong>
          <Select
            aria-label="Explore a tradition"
            value={branch}
            popupMatchSelectWidth={false}
            options={branches.map((value) => ({ value, label: value }))}
            onChange={(value) => change({ level, branch: value })}
          />
        </div>
      )}
      <div className={stacked ? "spell-stack" : undefined}>
        {showMatrix && (
          <div className="spell-levels spell-matrix">
            {cadence.map((c) => (
              <p key={c}>{c}</p>
            ))}
            {slots}
            {levels.includes(null) && (
              <Button aria-pressed={level === null} onClick={() => inspect(null)}>
                Other timing
              </Button>
            )}
          </div>
        )}
        {(!showMatrix || hasDetail) && (
          <div
            className="spell-focus"
            id={id}
            tabIndex={-1}
            aria-label="Spell details"
            role="group"
          >
            <div className="spell-line">
              {showMatrix && level != null ? (
                <>
                  <h4 tabIndex={-1}>Level {level}</h4>
                  <Button
                    type="link"
                    size="small"
                    className="spell-return"
                    onClick={() => jump(".spell-matrix button[aria-pressed=true]")}
                  >
                    Back to row
                  </Button>
                </>
              ) : levels.length > 1 ? (
                <>
                  <h4>{reverse ? "Available levels" : "Advancement"}</h4>
                  <LevelPicker
                    compact={compact}
                    acquisition={links.some(
                      (l) => l.step?.spell?.trigger?.level === null,
                    )}
                    level={level}
                    levels={levels}
                    select={inspect}
                  />
                </>
              ) : (
                level != null && <h4>Level {level}</h4>
              )}
              {stacked && choices}
            </div>
            {hasDetail && (
              <div
                className={schedule ? "spell-learning" : undefined}
                aria-live="polite"
              >
                {!stacked && choices}
                {selected && detail?.(selected, current, change)}
                {exceptions.map(noteView)}
                {!selected && exceptions.length === 0 && (
                  <div className="spell-empty">
                    No ordinary spell picks at this level.
                  </div>
                )}
              </div>
            )}
            {!showMatrix && slots}
            {compact && selected && paths?.(selected, current, change)}
          </div>
        )}
      </div>
      {changes}
      {!compact && selected && paths?.(selected, current, change)}
    </div>
  );
}
