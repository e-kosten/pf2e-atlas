import { DEFAULT_MATCH_DISPLAY, type MatchDisplay } from "../search/searchPreferences";
import { useContext } from "react";
import { ReaderMatchNavigation } from "./ReaderMatchNavigation";
import { Flex, Typography, theme } from "antd";
import { ProgressionSubjectLink } from "./ProgressionSubjectLink";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import { recordDestination } from "../../app/destinations";
import type {
  QueryPredicate,
  RelationshipClauseSummaryView,
  SearchResultRow,
} from "../../generated/atlas";
import { RelationshipEvidence } from "./RelationshipEvidence";
import { MatchPreview } from "./MatchPreview";
import { SimilarityExplanation } from "./SimilarityExplanation";

export function SearchMatchContext({
  row,
  query,
  clauses,
  filter,
  generation,
  onRefresh,
  matchDisplay = DEFAULT_MATCH_DISPLAY,
  showSmallerWeights = false,
}: {
  row: SearchResultRow;
  query?: string;
  clauses?: RelationshipClauseSummaryView[];
  filter?: QueryPredicate | null;
  generation?: string;
  onRefresh?: () => Promise<void>;
  matchDisplay?: MatchDisplay;
  showSmallerWeights?: boolean;
}) {
  const { token } = theme.useToken();
  const onNavigate = useContext(ReaderMatchNavigation);
  if (matchDisplay === "hidden") return null;
  const phrase = query?.trim();
  const searchHeading = phrase
    ? `Search matches for ${phrase.startsWith('"') && phrase.endsWith('"') ? phrase : `“${phrase}”`}`
    : "Search matches";
  const similarity = matchDisplay === "detailed" ? row.similarity : undefined;
  const sections = !similarity || query?.trim() ? (row.matching_sections ?? []) : [];
  const evidence =
    generation && filter
      ? (row.relationship_evidence ?? []).filter((item) =>
          clauses?.some((clause) => clause.clause_id === item.clause_id),
        )
      : [];
  const actions = new Map(
    (generation && filter ? (row.progression_actions ?? []) : []).map((action) => [
      JSON.stringify([
        action.provider,
        action.decision,
        action.contributor,
        action.target,
        action.role,
      ]),
      action,
    ]),
  );
  if (!sections.length && !evidence.length && !similarity && !actions.size) return null;
  return (
    <div className="reader-match-context">
      {similarity && (
        <section aria-label="Similarity comparison">
          <Typography.Title level={3} style={{ fontSize: token.fontSizeLG, margin: 0 }}>
            Similarity comparison
          </Typography.Title>
          <SimilarityExplanation
            evidence={similarity}
            showSmallerWeights={showSmallerWeights}
            onNavigate={onNavigate ?? undefined}
          />
        </section>
      )}
      {!!sections.length && (
        <section aria-label="Search matches">
          <Typography.Title level={3} style={{ fontSize: token.fontSizeLG, margin: 0 }}>
            {searchHeading}
          </Typography.Title>
          <ul className="reader-match-context__sections">
            {sections.map((section) => (
              <li key={JSON.stringify(section.navigation)}>
                <Typography.Link
                  href={destinationHref(
                    recordDestination({
                      recordKey: section.navigation.record_key,
                      selection: section.navigation,
                    }),
                  )}
                  onClick={(event) => {
                    if (!onNavigate || !isPrimaryActivation(event)) return;
                    event.preventDefault();
                    onNavigate(section.navigation, event.currentTarget);
                  }}
                >
                  {section.label}
                </Typography.Link>
                <MatchPreview preview={section.preview} />
              </li>
            ))}
          </ul>
        </section>
      )}
      {!!actions.size && (
        <section aria-label="Matching progression">
          <Typography.Title level={3} style={{ fontSize: token.fontSizeLG, margin: 0 }}>
            Matching progression
          </Typography.Title>
          <ul className="reader-match-context__sections">
            {[...actions].map(([key, action]) => {
              const { provider, contributor, target, decision, role } = action;
              const label =
                action.direction === "outgoing"
                  ? action.provider_label
                  : action.target_label;
              const context = label + " with " + action.contributor_label;
              const title = role === "offers" ? "View choice" : "View conditions";
              return (
                <li key={key}>
                  <Flex wrap align="baseline" gap="small">
                    <span>{context}</span>
                    <ProgressionSubjectLink
                      subject={{ kind: "record", record_key: provider }}
                      label={action.provider_label}
                      accessibleLabel={title + " for " + context}
                      focus={{ provider, contributor, target, decision, role }}
                    >
                      {title}
                    </ProgressionSubjectLink>
                  </Flex>
                </li>
              );
            })}
          </ul>
        </section>
      )}
      {!!evidence.length && (
        <section aria-label="Matching reference links">
          <Typography.Title level={3} style={{ fontSize: token.fontSizeLG, margin: 0 }}>
            Reference links
          </Typography.Title>
          {evidence.map((item) => (
            <RelationshipEvidence
              key={item.clause_id}
              evidence={item}
              summary={clauses!.find((clause) => clause.clause_id === item.clause_id)!}
              filter={filter!}
              generation={generation!}
              resultKey={row.record.record_key}
              onRefresh={onRefresh}
              onNavigate={onNavigate ?? undefined}
            />
          ))}
        </section>
      )}
    </div>
  );
}
