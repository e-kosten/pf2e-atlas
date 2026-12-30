import { createContext, useContext, useState, type ReactNode } from "react";
import { Button, Segmented, Select } from "antd";
import { useQueryClient, useInfiniteQuery } from "@tanstack/react-query";
import type {
  ProgressionGraphLinkView as Connection,
  ProgressionLinkView as Link,
  ClassCastingView,
  SpellSearchScope,
} from "../../generated/atlas";
import { boundReferenceMeta } from "../queries/referenceQueries";
import { LoadingStatus } from "../ui/LoadingStatus";
import { readSubject, invalidProgressionResponse } from "./recordExploreQueries";
import { ClassBrowseLink, ClassRecordLink } from "./ReferenceProfiles";
import { ListLink, RequirementLink } from "./ProgressionListLinks";
import { requirementPhrase } from "./progressionRequirementPresentation";
import {
  ProgressionActivation,
  ProgressionSubjectLink,
} from "./ProgressionSubjectLink";
import { rootNavigation } from "./useReferenceReading";
import { ReadRecord } from "./ProgressionRelationship";
import { ProgressionCasting } from "./ProgressionCasting";
import type { ScheduleState } from "./ProgressionOutcomes";
import "./spellProgression.css";

export const SpellVisit = createContext<string | undefined>(undefined);
export function offerFor(link: Link, generation: string): SpellSearchScope | undefined {
  const spell = link.step?.spell;
  const scope = spell?.offer_scope ?? link.visit_scope;
  if (!spell || !scope || link.subject.kind !== "requirement") return;
  return { key: link.subject.key, visit_scope: scope, artifact_generation: generation };
}

export function SpellBrowse({
  link,
  generation,
  children,
}: {
  link: Link;
  generation: string;
  children?: ReactNode;
}) {
  const activation = useContext(ProgressionActivation);
  const offer = offerFor(link, generation);
  if (!offer) return <ListLink link={link} />;
  const count = link.option_count ?? link.step?.spell?.structural_count;
  return (
    <ClassBrowseLink
      offer={offer}
      predicate={link.step?.spell?.browse?.predicate ?? null}
      onBrowse={activation?.browse}
    >
      {children ?? "Search " + count + (count === 1 ? " spell" : " spells")}
    </ClassBrowseLink>
  );
}

function SpellPaths({ scope }: { scope: SpellSearchScope }) {
  const query = useInfiniteQuery({
    queryKey: ["spell-paths", scope],
    meta: boundReferenceMeta(scope.artifact_generation),
    retry: false,
    staleTime: Infinity,
    initialPageParam: 0,
    queryFn: async ({ signal, pageParam }) => {
      const { result } = await readSubject(
        scope.key,
        scope.artifact_generation,
        { kind: "spell_paths", offset: pageParam },
        signal,
        { scope: scope.visit_scope },
      );
      if (result.kind !== "spell_paths") throw invalidProgressionResponse();
      return result;
    },
    getNextPageParam: (page) => page.options.next_offset ?? undefined,
  });
  if (query.isPending) return <LoadingStatus label="Checking spell prerequisites…" />;
  const pages = query.data?.pages;
  return (
    <>
      {pages && pages[0].total > 0 && (
        <div className="spell-paths">
          <h4>Spells used in prerequisites · {pages[0].total}</h4>
          <div className="record-progression__note">
            These paths still require the conditions shown.
          </div>
          {pages.map((page) =>
            page.options.entries.map((entry) => {
              const link = entry.actions?.[0];
              return (
                <div className="spell-path" key={entry.id}>
                  <div>
                    {link && <ListLink link={link} />}
                    <ReadRecord
                      navigation={entry.navigation}
                      label={"Read " + entry.title}
                    />
                    {entry.qualifications?.map((q) => (
                      <div key={q}>{q}</div>
                    ))}
                  </div>
                  <div>
                    {page.targets[entry.navigation.record_key].map((target) => (
                      <div key={target.navigation.record_key}>
                        <ProgressionSubjectLink
                          subject={{
                            kind: "record",
                            record_key: target.navigation.record_key,
                          }}
                          label={target.title}
                        >
                          {target.title}
                        </ProgressionSubjectLink>
                        <div className="record-progression__note">
                          {requirementPhrase(target.requirements, (q) => (
                            <RequirementLink item={q} />
                          ))}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              );
            }),
          )}
          {query.hasNextPage && (
            <Button
              loading={query.isFetchingNextPage}
              onClick={() => void query.fetchNextPage()}
            >
              More spell paths
            </Button>
          )}
        </div>
      )}
      {query.isError && (
        <div role="alert">
          Spell paths unavailable.{" "}
          <Button size="small" onClick={() => void query.refetch()}>
            Retry
          </Button>
        </div>
      )}
    </>
  );
}

export function levelOf(link: Link) {
  const spell = link.step?.spell;
  return spell?.source.level ?? spell?.trigger?.level ?? 1;
}

export function spellRule(connection: Connection) {
  const route = connection.route;
  if (route.kind !== "effect") return;
  const effect = route.outcome.effect;
  if (effect.kind === "advancement" && effect.value.kind === "spell")
    return effect.value.value;
}

export function SpellRules({
  connections,
  offers,
  renderAction,
}: {
  renderAction?: (connections: Connection[]) => ReactNode;
  connections: Connection[];
  offers: readonly Link[];
}) {
  const groups = new Map<string, Connection[]>();
  for (const link of connections) {
    const key = JSON.stringify([link.neighbor.subject, link.neighbor.visit_scope]);
    const rows = groups.get(key) ?? [];
    rows.push(link);
    groups.set(key, rows);
  }
  return Array.from(groups, ([key, rows]) => {
    const { neighbor } = rows[0];
    const remaining = rows.filter(
      (row) =>
        !offers.some(
          (link) =>
            row.route.kind === "effect" &&
            link.step?.spell?.address === row.route.outcome.spell_address &&
            !link.step?.spell?.trigger,
        ),
    );
    return (
      <div key={key} className="spell-rules">
        <ProgressionSubjectLink
          subject={neighbor.subject}
          label={neighbor.label}
          visitScope={neighbor.visit_scope}
        >
          {neighbor.label}
        </ProgressionSubjectLink>
        {renderAction?.(rows)}
        {remaining.length > 0 && (
          <ul>
            {remaining.map(
              ({ route }) =>
                route.kind === "effect" && (
                  <li key={route.id}>
                    {route.level != null && "Level " + route.level + " · "}
                    {route.notes?.join(" ") || route.label}{" "}
                    {route.evidence && (
                      <ReadRecord navigation={route.evidence} label="Read rule" />
                    )}
                  </li>
                ),
            )}
          </ul>
        )}
      </div>
    );
  });
}

export function SpellProgression({
  links,
  generation,
  schedule,
  schedules,
  renderAction,
  provider,
  reverse = false,
}: {
  links: readonly Link[];
  generation: string;
  schedule?: ClassCastingView | null;
  schedules?: ScheduleState;
  renderAction?: (link: Link) => ReactNode;
  provider?: string;
  reverse?: boolean;
}) {
  const sorted = [...links].sort((a, b) => levelOf(a) - levelOf(b));
  const visit = useContext(SpellVisit);
  const client = useQueryClient();
  const key = [
    "spell-inspection",
    generation,
    visit,
    reverse,
    sorted[0]?.step?.provider,
  ];
  const [chosen, setChosen] = useState<string | undefined>(() =>
    visit ? client.getQueryData<string>(key) : undefined,
  );
  const [compare, setCompare] = useState(false);
  const selected = sorted.find((l) => l.step?.offer === chosen) ?? sorted[0];
  const [extra, setExtra] = useState<number>();
  if (!selected) return null;
  const level = extra ?? levelOf(selected);
  const levels = [
    ...new Set([
      ...sorted.map(levelOf),
      ...(schedule?.tables[0]?.rows.map((r) => Number(r.cells[0].text)) ?? []),
    ]),
  ].sort((a, b) => a - b);
  const active = sorted.filter((l) => levelOf(l) === level);
  const scope = offerFor(selected, generation);
  const multiple = levels.length > 1;
  const compareKey = "spell-levels:" + selected.step?.provider;
  const all = multiple && (schedules ? schedules.isOpen(compareKey) : compare);
  const inspect = (link: Link) => {
    setExtra(undefined);
    setChosen(link.step?.offer);
    if (visit) client.setQueryData(key, link.step?.offer);
  };
  const series = new Map(
    sorted
      .filter((l) => l.step?.spell?.cadence)
      .map((l) => [l.step?.spell?.series, l.step!.spell!.cadence]),
  );
  const table = schedule?.tables[0];

  const source = schedule?.source;
  const activeSpell = selected.step!.spell!;
  const terms = selected.qualifications?.slice(reverse && !provider ? 1 : 0) ?? [];
  const activeChoice = active.includes(selected);
  const starting = sorted.filter((l) => levelOf(l) === 1);
  const recurring = sorted.filter((l) => levelOf(l) !== 1);
  const timeline = multiple && !!schedule && starting.length > 0;
  function row(l: Link, compact = false) {
    const s = l.step!.spell!;
    const current = activeChoice && selected === l;
    const hasSummary =
      !!schedule && s.source.effect.kind === "rule" && s.summary !== s.source.written;
    return (
      <div className="spell-offer__row" key={l.step!.offer} data-active={current}>
        {all && !compact && (
          <Button
            type={current ? "primary" : "text"}
            size="small"
            aria-pressed={current}
            onClick={() => {
              inspect(l);
              if (schedules) schedules.setOpen(compareKey, false);
              else setCompare(false);
            }}
          >
            Level {levelOf(l)}
          </Button>
        )}
        <div className="spell-offer__rule">
          <strong>
            {hasSummary
              ? s.summary
              : (l.qualifications?.[reverse && !provider ? 1 : 0] ?? s.summary)}
          </strong>
          {!hasSummary &&
            l.qualifications
              ?.slice(reverse && !provider ? 2 : 1)
              .map((term) => <div key={term}>{term}</div>)}
        </div>
        <SpellBrowse link={l} generation={generation} />
        {(compact || (!all && active.length > 1)) && (
          <Button
            size="small"
            type={current ? "primary" : "default"}
            aria-label={"Show paths for " + s.summary}
            aria-pressed={current}
            onClick={() => inspect(l)}
          >
            Paths
          </Button>
        )}
        {renderAction?.(l)}
      </div>
    );
  }
  const notes = schedule?.notes ?? [];
  function capacity(n: number) {
    const daily = table?.rows.find((r) => r.cells[0].text === String(n));
    if (!table || !daily) return null;
    return (
      <div className="spell-daily">
        <strong>{table.label} per day</strong>{" "}
        {daily.cells
          .slice(1)
          .flatMap((cell, i) =>
            cell.text === "—" ? [] : [table.columns[i + 1] + " × " + cell.text],
          )
          .join(" · ")}{" "}
        {source && (
          <ClassRecordLink
            navigation={{ ...source, field: null, passage: null }}
            landing={source}
          >
            Class table
          </ClassRecordLink>
        )}
      </div>
    );
  }

  return (
    <div className="spell-offer">
      {reverse && (
        <strong>
          <ProgressionSubjectLink
            subject={{ kind: "record", record_key: selected.step!.provider }}
            label={provider ?? selected.qualifications?.[0] ?? selected.title}
          >
            {provider ?? selected.qualifications?.[0] ?? selected.title}
          </ProgressionSubjectLink>
        </strong>
      )}
      {timeline && (
        <section className="spell-start">
          <h4>At level 1</h4>
          {starting.map((l) => row(l, true))}
          {capacity(1)}
        </section>
      )}
      {multiple && (
        <div className="spell-tools">
          <h4>{reverse ? "Available levels" : "Advancement"}</h4>
          <Segmented
            options={["One level", "All levels"]}
            value={all ? "All levels" : "One level"}
            onChange={(s) =>
              schedules
                ? schedules.setOpen(compareKey, s === "All levels")
                : setCompare(s === "All levels")
            }
          />
          <Select
            aria-label="Inspect level"
            value={level}
            onChange={(n) => {
              const next = sorted.find((l) => levelOf(l) === n);
              if (next) inspect(next);
              else setExtra(n);
            }}
            options={levels.map((n) => ({ value: n, label: "Level " + n }))}
          />
        </div>
      )}
      {!reverse && Array.from(series, ([key, text]) => <div key={key}>{text}</div>)}
      {(!timeline || level !== 1 || all) && (
        <div className="spell-offer__list">
          {(all ? (timeline ? recurring : sorted) : active).map((l) => row(l))}
          {!all && capacity(level)}
        </div>
      )}
      {!all &&
        notes.map(({ rule, text }) => (
          <div className="record-progression__note" key={rule.record_key}>
            <ClassRecordLink navigation={rootNavigation(rule.record_key)}>
              {rule.title}
            </ClassRecordLink>{" "}
            · {text.replace(/^\* /, "")}
          </div>
        ))}
      {all && schedule && schedules && (
        <ProgressionCasting schedule={schedule} schedules={schedules} showTable />
      )}
      {schedule && activeChoice && activeSpell.source.effect.kind === "rule" && (
        <div className="record-progression__note">
          {terms.filter((q) => q !== activeSpell.source.written).join(" ")}
        </div>
      )}
      {!reverse && scope && activeChoice && <SpellPaths scope={scope} />}
    </div>
  );
}

export function SpellSources({
  renderAction,
  links,
  generation,
  provider,
}: {
  links: readonly Link[];
  generation: string;
  provider?: string;
  renderAction?: (link: Link) => ReactNode;
}) {
  const groups = new Map<string, Link[]>();
  for (const link of links) {
    const spell = link.step?.spell;
    if (!spell) continue;
    const key = spell.series;
    const group = groups.get(key) ?? [];
    group.push(link);
    groups.set(key, group);
  }
  return Array.from(groups, ([key, group]) => (
    <SpellProgression
      key={key}
      links={group}
      provider={provider}
      renderAction={renderAction}
      generation={generation}
      reverse
    />
  ));
}
