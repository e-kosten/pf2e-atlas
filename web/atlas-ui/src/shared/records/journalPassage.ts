import type { RecordNavigationView } from "../../generated/atlas";

export function isJournalPassage(navigation?: RecordNavigationView | null) {
  return (
    navigation?.field === "/text/content" &&
    navigation.embedded_path[0]?.collection === "/pages" &&
    navigation.passage?.kind === "html_section"
  );
}

export type JournalPassageFocus = {
  navigation: RecordNavigationView;
  onReady?: (target?: HTMLElement) => void;
};
