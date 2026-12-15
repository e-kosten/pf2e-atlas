function compareTags(left: string, right: string) {
  return (
    left.localeCompare(right, undefined, { sensitivity: "base" }) ||
    (left < right ? -1 : left > right ? 1 : 0)
  );
}

// A single item keeps the first spelling of each label.
export function normalizeTags(values: readonly string[] | undefined): string[] {
  const unique = new Map<string, string>();
  for (const value of values ?? []) {
    const tag = value.trim();
    const key = tag.toLowerCase();
    if (tag && !unique.has(key)) unique.set(key, tag);
  }
  return [...unique.values()].sort(compareTags);
}

export function sameTags(left: readonly string[], right: readonly string[]) {
  const a = normalizeTags(left);
  const b = normalizeTags(right);
  return a.length === b.length && a.every((tag, index) => tag === b[index]);
}

// Different items can use different spellings. Filters match each literally.
export function normalizeTagFilters(values: readonly string[] | undefined): string[] {
  const tags = (values ?? []).map((value) => value.trim()).filter(Boolean);
  return [...new Set(tags)].sort(compareTags);
}

export function savedTagOptions(rows: readonly { tags: string[] }[]): string[] {
  const tags = new Set<string>();
  for (const row of rows) {
    for (const tag of row.tags) tags.add(tag);
  }
  return [...tags].sort(compareTags);
}
