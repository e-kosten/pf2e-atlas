import type { RecordNavigationView, SearchResultRow } from "../../generated/atlas";
import { recordNavigationIdentity } from "./recordNavigationIdentity";

export function journalPageResultKey(navigation: RecordNavigationView): string {
  return recordNavigationIdentity(navigation.record_key, {
    ...navigation,
    field: null,
    passage: null,
    spell_rank: undefined,
  });
}

export function searchResultKey(row: SearchResultRow): string {
  return row.journal_page
    ? journalPageResultKey(row.journal_page.navigation)
    : row.record.record_key;
}
