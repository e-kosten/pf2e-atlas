import type { RecordDetailView, RecordNavigationView } from "../../generated/atlas";

import { sameSelection } from "../filters/linkPredicates";

// Selecting a spell without an explicit rank resolves to its base rank.
// Only that default is interchangeable with the unranked request.
export function matchesReadingSelection(
  request: RecordNavigationView,
  { selected, presentation: { body } }: RecordDetailView,
) {
  const baseRank = body.kind === "spell" ? body.value.base_rank.value : undefined;
  if (
    request.spell_rank == null &&
    baseRank != null &&
    selected.spell_rank === baseRank
  )
    return sameSelection({ ...request, spell_rank: baseRank }, selected);
  return sameSelection(request, selected);
}

export function readingNavigationForUrl(
  selected: RecordNavigationView,
  request?: {
    navigation?: RecordNavigationView;
    match?: RecordNavigationView;
  } | null,
): RecordNavigationView {
  const sameDocument = (navigation: RecordNavigationView | undefined) =>
    navigation?.record_key === selected.record_key &&
    JSON.stringify(navigation.embedded_path) === JSON.stringify(selected.embedded_path);
  const match = sameDocument(request?.match) ? request?.match : undefined;
  const navigation = sameDocument(request?.navigation)
    ? request?.navigation
    : undefined;
  const rank = match?.spell_rank ?? navigation?.spell_rank;
  const { spell_rank: _resolvedRank, ...address } = selected;
  return rank === undefined ? address : { ...address, spell_rank: rank };
}

export function journalPageNavigation(
  detail: RecordDetailView,
): RecordNavigationView | undefined {
  if (detail.presentation.body.kind !== "journal_page") return undefined;
  const { record_key, embedded_path, source_fingerprint } = detail.selected;
  return { record_key, embedded_path, source_fingerprint, field: null, passage: null };
}
