import { createContext, useContext } from "react";
import { AtlasLink } from "../../app/AtlasLink";
import { progressionDestination, searchDestination } from "../../app/destinations";
import type { SpellSearchView } from "../../generated/atlas";
import { searchStateQueryString, type SearchFormState } from "../filters/searchState";

export const SpellMatches = createContext<SpellSearchView | undefined>(undefined);

export function SpellSearchNote({ recordKey }: { recordKey: string }) {
  const match = useContext(SpellMatches)?.members.find(
    (m) => m.record_key === recordKey,
  );
  if (!match) return null;
  return (
    <div className="spell-search-note">
      {match.qualifications.join(" ")}{" "}
      <AtlasLink
        {...progressionDestination(
          { kind: "record", record_key: recordKey, visit_scope: match.visit_scope },
          "list",
        )}
      >
        Progression
      </AtlasLink>
    </div>
  );
}

export function SpellSearchHeader({
  search,
  offer,
  profile,
}: {
  search: SearchFormState;
  offer?: SpellSearchView;
  profile?: string | null;
}) {
  const scope = search.spellOffer;
  if (!scope) return null;
  const spell = offer?.source.choice.step?.spell;
  const level = spell?.source.level ?? spell?.trigger?.level;
  return (
    <section className="spell-search-source" aria-label="Spell choice">
      <div>
        <strong>
          <AtlasLink
            {...progressionDestination(
              { kind: "requirement", key: scope.key, visit_scope: scope.visit_scope },
              spell?.graph ? "graph" : "list",
            )}
          >
            {offer?.source.provider.label ?? "Return to spell choice"}
            {spell?.graph
              ? " · " + spell.graph.label + " · " + spell.graph.timing
              : level
                ? " · Level " + level
                : ""}
          </AtlasLink>
        </strong>
        {offer && (
          <>
            {" "}
            · {offer.candidates} potential {offer.candidates === 1 ? "spell" : "spells"}{" "}
            · {(spell?.graph?.details ?? offer.source.choice.qualifications)?.join(" ")}
          </>
        )}
      </div>
      {offer && (
        <div>
          <AtlasLink
            {...searchDestination({
              query: searchStateQueryString(
                { ...search, spellOffer: undefined },
                profile,
              ),
            })}
          >
            Leave this choice
          </AtlasLink>{" "}
          · Keep current filters and drop source restrictions.
        </div>
      )}
    </section>
  );
}
