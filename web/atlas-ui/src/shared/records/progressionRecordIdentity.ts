import type {
  ProgressionRecordIdentityView,
  RecordNavigationView,
} from "../../generated/atlas";

type NamedRecord = {
  label: string;
  navigation?: RecordNavigationView | null;
  identity?: ProgressionRecordIdentityView;
};

export type RecordCaption = { text: string; disambiguates: boolean };

// Compare captions to decide where readers need help. Only keys establish identity.
export function recordCaptions(rows: readonly NamedRecord[], parent?: NamedRecord) {
  const kinds = new Set<string>();
  const names = new Map<string, Set<string>>();
  const byKind = new Map<string, Set<string>>();
  function remember({ label, navigation, identity }: NamedRecord) {
    if (!navigation) return;
    for (const [map, token] of [
      [names, label],
      [byKind, JSON.stringify([label, identity?.kind])],
    ] as const) {
      const keys = map.get(token) ?? new Set<string>();
      keys.add(navigation.record_key);
      map.set(token, keys);
    }
  }
  if (parent) remember(parent);
  for (const row of rows) {
    if (row.identity) kinds.add(row.identity.kind);
    remember(row);
  }
  return (
    { label, identity }: NamedRecord,
    mixedKinds = kinds.size > 1,
  ): RecordCaption | undefined => {
    if (!identity) return;
    if ((byKind.get(JSON.stringify([label, identity.kind]))?.size ?? 0) > 1)
      return { text: `${identity.kind} · ${identity.source}`, disambiguates: true };
    const disambiguates = label === parent?.label || (names.get(label)?.size ?? 0) > 1;
    if (mixedKinds || disambiguates) return { text: identity.kind, disambiguates };
  };
}
