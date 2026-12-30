import { useContext, type ReactNode } from "react";
import { Button } from "antd";
import { SpellPrerequisites, useSpellPaths } from "./SpellPrerequisites";
import type {
  ProgressionGraphLinkView as Connection,
  ProgressionLinkView as Link,
  ClassCastingView,
  SpellSearchScope,
} from "../../generated/atlas";

import { LoadingStatus } from "../ui/LoadingStatus";

import { ClassBrowseLink } from "./ReferenceProfiles";
import { SpellListBrowse } from "./ProgressionOutcomes";
import { ListLink, RequirementLink } from "./ProgressionListLinks";
import { requirementPhrase } from "./progressionRequirementPresentation";
import {
  ProgressionActivation,
  ProgressionSubjectLink,
} from "./ProgressionSubjectLink";
import { recordNavigationIdentity } from "./recordNavigationIdentity";
import { ReadRecord } from "./ProgressionRelationship";
import { compactSpellRank, ProgressionCasting } from "./ProgressionCasting";
import type { Inspection } from "./spellInspection";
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

function GraphSpellPaths({
  scope,
  label,
  current,
  change,
}: {
  scope: SpellSearchScope;
  label: string;
  current: Inspection;
  change: (next: Inspection) => void;
}) {
  const query = useSpellPaths({ scope, label }, "graph");
  const pages = query.data?.pages;
  const previous = query.isPlaceholderData;
  const first = pages?.[0];
  const entries =
    pages?.flatMap((page) =>
      page.options.entries.map((entry) => ({
        entry,
        targets: page.targets[entry.navigation.record_key],
      })),
    ) ?? [];
  const open = previous ? undefined : current.path;
  const shown = current.expanded ? entries : entries.slice(0, 3);
  const total = first?.total ?? 0;
  return (
    <>
      {!!total && (
        <div className="spell-paths" inert={previous} aria-busy={previous}>
          <h4>Spells used in prerequisites · {total}</h4>
          {previous && (
            <div className="spell-key">Previous results · {first?.label}</div>
          )}
          {shown.map(({ entry, targets }) => {
            const link = entry.actions?.[0];
            return (
              <div className="spell-path" key={entry.id}>
                <div className="spell-line">
                  <div>
                    {link ? <ListLink link={link} /> : entry.title}{" "}
                    <ReadRecord
                      navigation={entry.navigation}
                      label={"Read " + entry.title}
                    />
                  </div>
                  <Button
                    size="small"
                    type="text"
                    aria-label={"Prerequisites for " + entry.title}
                    aria-expanded={open === entry.id}
                    onClick={() =>
                      change({
                        ...current,
                        path: open === entry.id ? undefined : entry.id,
                      })
                    }
                  >
                    {targets.length} {targets.length === 1 ? "feat" : "feats"}{" "}
                    {open === entry.id ? "−" : "+"}
                  </Button>
                </div>
                {entry.qualifications?.map((q) => (
                  <div key={q} className="spell-key">
                    {q}
                  </div>
                ))}
                {open === entry.id && (
                  <div className="spell-targets">
                    {targets.map((target) => (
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
                )}
              </div>
            );
          })}
          {entries.length > 3 && (
            <Button
              size="small"
              aria-expanded={!!current.expanded}
              onClick={() =>
                change({ ...current, expanded: !current.expanded, path: undefined })
              }
            >
              {current.expanded
                ? "Show fewer"
                : (query.hasNextPage ? "Show " : "Show all ") +
                  entries.length +
                  " spells"}
            </Button>
          )}
          {(current.expanded || entries.length <= 3) && query.hasNextPage && (
            <Button
              loading={query.isFetchingNextPage}
              onClick={() => void query.fetchNextPage()}
            >
              More spell paths
            </Button>
          )}
        </div>
      )}
      {(query.isPending || previous) && (
        <LoadingStatus key={scope.visit_scope} label="Checking spell prerequisites…" />
      )}
      {query.isError && (
        <div role="alert">
          Spell paths unavailable.{" "}
          <Button
            size="small"
            onClick={() =>
              void (query.isFetchNextPageError
                ? query.fetchNextPage()
                : query.refetch())
            }
          >
            Retry
          </Button>
        </div>
      )}
    </>
  );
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
  source,
  renderAction,
}: {
  source?: string;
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
    if (!renderAction && !remaining.length) return null;
    const destinations = new Map<string, string>();
    const searches = new Map<
      string,
      NonNullable<Connection["neighbor"]["spell_search"]>
    >();
    const sharedSearches = new Set<string>();
    if (!renderAction) {
      for (const { route } of remaining) {
        if (route.kind !== "effect") continue;
        const action = route.outcome.spell_search;
        if (action) {
          const key = JSON.stringify(action);
          if (searches.has(key)) sharedSearches.add(key);
          searches.set(key, action);
        }
        if (!route.evidence) continue;
        const id = recordNavigationIdentity(route.evidence.record_key, route.evidence);
        if (!destinations.has(id)) destinations.set(id, route.id);
      }
    }
    // Several rules can offer the same browse action. Distinct filters
    // may still share its label, so keep those beside their own rules.
    const sharedLabels = new Set(
      Array.from(sharedSearches, (id) => searches.get(id)?.label),
    );
    const first = remaining[0]?.route;
    const shared =
      destinations.size === 1 &&
      first?.kind === "effect" &&
      remaining.every(({ route }) => route.kind === "effect" && route.evidence)
        ? first.evidence
        : undefined;
    const tradition = spellRule(rows[0])?.tradition;
    return (
      <div
        key={key}
        className={renderAction ? "spell-rules" : "spell-rules spell-list-rules"}
      >
        {renderAction ? (
          <ProgressionSubjectLink
            subject={neighbor.subject}
            label={neighbor.label}
            visitScope={neighbor.visit_scope}
          >
            {neighbor.label}
          </ProgressionSubjectLink>
        ) : (
          <div>
            <strong>
              {tradition && groups.size > 1
                ? neighbor.label + " rules"
                : "Spellcasting rules"}
            </strong>{" "}
            {shared && (
              <ReadRecord
                navigation={shared}
                label={"Read " + (source ?? neighbor.label)}
              />
            )}
          </div>
        )}
        {Array.from(sharedSearches, (id) => (
          <div key={id} className="record-progression__meta">
            <SpellListBrowse action={searches.get(id)} />
          </div>
        ))}
        {renderAction?.(rows)}
        {remaining.length > 0 && (
          <ul>
            {remaining.map(
              ({ route }) =>
                route.kind === "effect" && (
                  <li key={route.id}>
                    {route.level != null && "Level " + route.level + " · "}
                    {route.notes?.join(" ") || route.label}{" "}
                    {!renderAction &&
                      route.outcome.spell_search &&
                      !sharedSearches.has(
                        JSON.stringify(route.outcome.spell_search),
                      ) && (
                        <SpellListBrowse action={route.outcome.spell_search}>
                          {sharedLabels.has(route.outcome.spell_search.label) ? (
                            <>
                              Search
                              <span className="sr-only">
                                {" "}
                                · {route.notes?.join(" ") || route.label}
                              </span>
                            </>
                          ) : (
                            route.outcome.spell_search.label
                          )}
                        </SpellListBrowse>
                      )}{" "}
                    {route.evidence &&
                      !shared &&
                      (renderAction ||
                        destinations.get(
                          recordNavigationIdentity(
                            route.evidence.record_key,
                            route.evidence,
                          ),
                        ) === route.id) && (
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
  renderAction,
  provider,
  reverse = false,
  frame,
}: {
  renderAction?: (link: Link) => ReactNode;
  links: readonly Link[];
  generation: string;
  schedule?: ClassCastingView | null;
  provider?: string;
  reverse?: boolean;
  frame?: string;
}) {
  const first = links[0];
  if (!first?.step?.spell) return null;
  const identity = JSON.stringify([
    renderAction ? "graph" : "list",
    generation,
    frame,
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
        compact={frame !== undefined}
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
            !renderAction &&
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
                {renderAction?.(link)}
              </div>
              {split && !access && (
                <div className="spell-key">
                  {conditional === 1
                    ? "1 spell requires learning or discovery."
                    : conditional + " spells require learning or discovery."}
                </div>
              )}
              {renderAction && conditional > 0 && (
                <div className="spell-key">
                  {access
                    ? spell.structural_count -
                      conditional +
                      " common · " +
                      conditional +
                      " require access"
                    : conditional + " with conditions"}
                </div>
              )}
            </div>
          );
        }}
        paths={
          reverse
            ? undefined
            : (link, current, change) => {
                const scope = offerFor(link, generation);
                if (!scope) return null;
                const label =
                  (current.level != null ? "Level " + current.level + " · " : "") +
                  link.step!.spell!.summary;
                if (!renderAction) {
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
                return (
                  <GraphSpellPaths
                    key={identity}
                    scope={scope}
                    current={current}
                    change={change}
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
  frame,
  renderAction,
  links,
  generation,
  provider,
}: {
  links: readonly Link[];
  frame?: string;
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
      frame={frame}
      links={group}
      provider={provider}
      renderAction={renderAction}
      generation={generation}
      reverse
    />
  ));
}
