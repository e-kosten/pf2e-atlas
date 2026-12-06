import {
  progressionLocation,
  progressionResults,
  progressionSearch,
} from "./progressionLocation";

it("preserves a qualified requirement's UTF-8 key and selected view", () => {
  const subject = { kind: "requirement", key: '{"name":"Émigré Lore"}' } as const;
  const search = progressionSearch(subject, "graph");
  expect(search.requirement).toMatch(/^[A-Za-z0-9_-]+$/);
  expect(progressionLocation(search)).toEqual({ subject, mode: "graph" });
});

it("keeps conflicting or malformed subject links recoverable in Progression", () => {
  expect(progressionLocation({ record: "a:b", requirement: "e30" })).toEqual({
    invalid: true,
  });
  expect(progressionLocation({ requirement: "?" })).toEqual({ invalid: true });
  expect(progressionLocation({ requirement: "_w" })).toEqual({ invalid: true });
});

it("keeps complete Unicode characters at the Finder URL limit", () => {
  const text = "𐐷".repeat(179) + "é";
  expect(progressionResults({ q: `  ${text}界  ` }).text).toBe(text);
});
