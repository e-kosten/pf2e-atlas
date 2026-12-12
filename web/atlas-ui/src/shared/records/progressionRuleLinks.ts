import type {
  ProgressionPathAccessView,
  RecordNavigationView,
} from "../../generated/atlas";
import { isJournalPassage } from "./journalPassage";
import { recordNavigationIdentity } from "./recordNavigationIdentity";

type ReadingDestination = RecordNavigationView | null | undefined;

type RuleLink = {
  navigation: RecordNavigationView;
  label: string;
};

export function ruleLinkKey({ navigation }: RuleLink) {
  return recordNavigationIdentity(navigation.record_key, navigation);
}

export function ruleLinkReading({ navigation }: RuleLink) {
  return { selection: { ...navigation, passage: null }, landing: navigation };
}

export function distinctRuleLinks(
  links: readonly (RuleLink | undefined)[],
  ...ordinaryReads: ReadingDestination[]
): RuleLink[] {
  const seen = new Set(
    ordinaryReads.flatMap((read) =>
      read ? [recordNavigationIdentity(read.record_key, read)] : [],
    ),
  );
  return links.filter((link): link is RuleLink => {
    if (!link) return false;
    const key = ruleLinkKey(link);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

export function connectionRuleLink(
  route: ProgressionPathAccessView,
): RuleLink | undefined {
  if (
    route.kind !== "offer" ||
    (route.label !== "Archetype feat" && route.label !== "Skill feat")
  )
    return;
  const navigation = route.evidence;
  if (navigation && isJournalPassage(navigation)) {
    return { navigation, label: "Read offer in archetype rules" };
  }
}
