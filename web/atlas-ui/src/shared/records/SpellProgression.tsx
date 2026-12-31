import { useContext, type ReactNode } from "react";
import { SpellPrerequisites } from "./SpellPrerequisites";
import type {
  ProgressionLinkView as Link,
  ClassCastingView,
  SpellSearchScope,
} from "../../generated/atlas";

import { ClassBrowseLink } from "./ReferenceProfiles";
import { ListLink } from "./ProgressionListLinks";
import {
  ProgressionActivation,
  ProgressionSubjectLink,
} from "./ProgressionSubjectLink";
import { compactSpellRank, ProgressionCasting } from "./ProgressionCasting";
import "./spellProgression.css";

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

export function SpellProgression({
  changes,
  links,
  generation,
  schedule,
  provider,
  reverse = false,
}: {
  changes?: ReactNode;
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
        reverse={reverse}
        detail={(link) => {
          const spell = link.step!.spell!;
          const terms = link.qualifications?.slice(reverse && !provider ? 1 : 0) ?? [];
          const summary =
            schedule && spell.source.effect.kind === "rule"
              ? spell.summary
              : (terms[0] ?? spell.summary);
          const conditional = spell.conditional_candidates;
          const rule =
            spell.source.effect.kind === "rule" ? spell.source.effect.rule : null;
          const access = rule?.pool.kind === "common_or_access";
          const split =
            conditional > 0 &&
            conditional <= spell.structural_count &&
            (link.option_count ?? spell.structural_count) === spell.structural_count;
          return (
            <div className="spell-pick">
              <strong>{summary}</strong>
              {terms
                .filter(
                  (t) => t !== summary && (!schedule || t !== spell.source.written),
                )
                .map((t) => (
                  <div className="spell-key" key={t}>
                    {t}
                  </div>
                ))}
              <div className="spell-browse">
                <SpellBrowse link={link} generation={generation} />
              </div>
              {split && !access && (
                <div className="spell-key">
                  {conditional === 1
                    ? "1 spell requires learning or discovery."
                    : conditional + " spells require learning or discovery."}
                </div>
              )}
            </div>
          );
        }}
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
