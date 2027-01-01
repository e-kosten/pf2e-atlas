import { classBranch } from "./spellOffer";
import { Select } from "antd";
import { distinctClassLabels, milestone, useSpellInspection } from "./spellInspection";
import type { SlotSchedule } from "./SpellChanges";
import { useContext, type ReactNode } from "react";
import { SpellPrerequisites } from "./SpellPrerequisites";
import type {
  ProgressionLinkView as Link,
  ClassCastingView,
} from "../../generated/atlas";

import { ClassBrowseLink } from "./ReferenceProfiles";
import { ListLink } from "./ProgressionListLinks";
import {
  ProgressionActivation,
  ProgressionSubjectLink,
} from "./ProgressionSubjectLink";
import { compactSpellRank, ProgressionCasting } from "./ProgressionCasting";
import "./spellProgression.css";

export type SpellPath = {
  key: string;
  visit_scope: string;
  artifact_generation: string;
};
export function offerFor(link: Link, generation: string): SpellPath | undefined {
  const spell = link.step?.spell;
  const scope = spell?.offer_scope ?? link.visit_scope;
  if (!spell || !scope || link.subject.kind !== "requirement") return;
  return { key: link.subject.key, visit_scope: scope, artifact_generation: generation };
}

export function SpellBrowse({
  link,
  generation,
  forClass,
  children,
}: {
  link: Link;
  generation: string;
  children?: ReactNode;
  forClass?: string;
}) {
  const activation = useContext(ProgressionActivation);
  const spell = link.step?.spell;
  if (!spell || (!spell.browse && !offerFor(link, generation)))
    return <ListLink link={link} />;
  const searchAll = spell.browse?.label === "Search all candidates";
  const count = searchAll
    ? spell.structural_count
    : (link.option_count ?? spell.structural_count);
  const label =
    (searchAll ? "Search all " : "Search ") +
    count +
    (count === 1 ? " spell" : " spells");
  return (
    <>
      <ClassBrowseLink
        predicate={spell.browse?.predicate ?? null}
        onBrowse={activation?.browse}
      >
        {searchAll ? label : (children ?? label)}
        {forClass && " · " + forClass}
      </ClassBrowseLink>
      {spell.exceptions?.map(({ record_key, title, qualification }) => (
        <span className="spell-key spell-exception" key={record_key}>
          <ProgressionSubjectLink
            subject={{ kind: "record", record_key }}
            label={title}
          >
            {title}
          </ProgressionSubjectLink>
          {" · "}
          {qualification}
        </span>
      ))}
    </>
  );
}

// The acquisition terms and Search links stay visible together. Only
// prerequisite links depend on which source the reader wants to trace.
function ClassSpellPaths({
  options,
  identity,
}: {
  options: { label: string; value: string; scope: SpellPath }[];
  identity: string;
}) {
  const [saved, save] = useSpellInspection<string>("paths:" + identity);
  const selected = options.find((o) => o.value === saved) ?? options[0];
  return (
    <SpellPrerequisites
      scope={selected.scope}
      label={selected.label}
      control={
        <div className="spell-scope">
          <span>Paths through</span>
          <Select
            aria-label="Paths through"
            value={selected.value}
            options={options.map(({ label, value }) => ({ label, value }))}
            onChange={save}
          />
        </div>
      }
    />
  );
}

export function SpellProgression({
  changes,
  slotSchedule,
  preparedOnly,
  links,
  generation,
  schedule,
  provider,
  reverse = false,
}: {
  changes?: ReactNode;
  slotSchedule?: SlotSchedule;
  preparedOnly?: boolean;
  links: readonly Link[];
  generation: string;
  schedule?: ClassCastingView | null;
  provider?: string;
  reverse?: boolean;
}) {
  const first = links[0];
  if (!first?.step?.spell) return null;
  const identity = JSON.stringify([
    "list",
    generation,
    reverse,
    first.step.provider,
    first.step.spell.series,
    first.step.offer,
  ]);
  function detail(link: Link, searches?: ReactNode) {
    const spell = link.step!.spell!;
    const terms = link.qualifications?.slice(reverse && !provider ? 1 : 0) ?? [];
    const summary =
      schedule && spell.source.effect.kind === "rule"
        ? spell.summary
        : (terms[0] ?? spell.summary);
    const conditional = spell.conditional_candidates;
    const split =
      conditional > 0 &&
      conditional <= spell.structural_count &&
      (link.option_count ?? spell.structural_count) === spell.structural_count;
    return (
      <div className="spell-pick">
        {!searches &&
          links.length === 1 &&
          spell.tradition_branch &&
          spell.class_branch && <div className="spell-key">{classBranch(spell)}</div>}
        {searches ? <p>{summary}</p> : <strong>{summary}</strong>}
        {terms
          .filter((t) => t !== summary && (!schedule || t !== spell.source.written))
          .map((t) => (
            <div className="spell-key" key={t}>
              {t}
            </div>
          ))}
        <div className={searches ? "spell-class-search" : "spell-browse"}>
          {searches ?? <SpellBrowse link={link} generation={generation} />}
        </div>
        {split && !spell.access_qualification && (
          <div className="spell-key">
            {conditional === 1
              ? "1 spell requires learning or discovery."
              : conditional + " spells require learning or discovery."}
          </div>
        )}
      </div>
    );
  }
  const labels = distinctClassLabels(links);
  if (
    !schedule &&
    !reverse &&
    labels &&
    links.length > 1 &&
    (!changes || preparedOnly) &&
    links.every((link) => {
      const spell = link.step?.spell;
      return (
        spell?.source.mode === "repertoire" &&
        !spell.trigger &&
        milestone(link) == null &&
        offerFor(link, generation)
      );
    })
  ) {
    const options = links
      .map((link, i) => ({
        link,
        label: labels[i],
        value: link.step!.offer,
        scope: offerFor(link, generation)!,
      }))
      .sort((a, b) => a.label.localeCompare(b.label));
    // A class can share its instructions across several traditions. Keep
    // each Search destination and prerequisite scope independently visitable.
    const groups = new Map<string, typeof options>();
    for (const option of options) {
      const spell = option.link.step!.spell!;
      const key =
        spell.tradition_branch &&
        spell.access_qualification &&
        option.link.qualifications?.length
          ? JSON.stringify([
              spell.class_branch,
              spell.picks,
              option.link.qualifications,
            ])
          : option.value;
      const group = groups.get(key);
      if (group) group.push(option);
      else groups.set(key, [option]);
    }
    return (
      <div className="spell-offer spell-alternatives">
        {changes && (
          <>
            <h4>Prepared</h4>
            {changes}
          </>
        )}
        <h4>Spontaneous</h4>
        {Array.from(groups, ([key, group]) => (
          <div key={key}>
            {detail(
              group[0].link,
              group.map(({ link, label, value }) => (
                <SpellBrowse
                  key={value}
                  link={link}
                  generation={generation}
                  forClass={label}
                />
              )),
            )}
          </div>
        ))}
        <ClassSpellPaths options={options} identity={identity} />
      </div>
    );
  }
  return (
    <>
      {reverse && (
        <strong>
          <ProgressionSubjectLink
            subject={{ kind: "record", record_key: first.step.provider }}
            label={provider ?? first.qualifications?.[0] ?? first.title}
          >
            {provider ?? first.qualifications?.[0] ?? first.title}
          </ProgressionSubjectLink>
        </strong>
      )}
      <ProgressionCasting
        key={identity}
        identity={identity}
        schedule={schedule}
        links={links}
        changes={changes}
        slotSchedule={slotSchedule}
        reverse={reverse}
        detail={detail}
        paths={
          reverse
            ? undefined
            : (link, current) => {
                const scope = offerFor(link, generation);
                if (!scope) return null;
                const label =
                  (current.level != null ? "Level " + current.level + " · " : "") +
                  link.step!.spell!.summary;
                const rank = compactSpellRank(link);
                return (
                  <SpellPrerequisites
                    previousLabel={
                      current.level != null && rank
                        ? "Level " + current.level + " · " + rank
                        : label
                    }
                    key={JSON.stringify([identity, generation, scope.key])}
                    scope={scope}
                    label={label}
                  />
                );
              }
        }
      />
    </>
  );
}

export function SpellSources({
  links,
  generation,
  provider,
}: {
  links: readonly Link[];
  generation: string;
  provider?: string;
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
      generation={generation}
      reverse
    />
  ));
}
