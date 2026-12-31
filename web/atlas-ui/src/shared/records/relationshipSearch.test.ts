import { atlasRouter } from "../../test/router";
import { stringifySearchParams } from "../../app/urlState";
import type { QueryRelationship } from "../../generated/atlas";
import { linkLeaf } from "../filters/linkPredicates";
import { linkClauses } from "../filters/linkPredicates";
import { relationshipSearchRoute } from "./relationshipSearch";
import {
  decodeSearchStateFromParams,
  DEFAULT_SEARCH_STATE,
  searchStateQueryString,
} from "../filters/searchState";

it("ANDs a record-origin condition with the entire previous tree while retaining text, filters and exact checked selection", () => {
  const constraint: QueryRelationship = {
    direction: "outgoing",
    selection: {
      record_key: "actors:selected",
      embedded_path: [{ collection: "items", identity: { Stable: "ability" } }],
      field: null,
      passage: null,
      source_fingerprint: "current-fingerprint",
    },
    include_contents: false,
  };
  const filter = { kind: "in" as const, field: "kind", values: ["spell"] };
  history.replaceState(
    null,
    "",
    "/search" +
      searchStateQueryString(
        {
          ...DEFAULT_SEARCH_STATE,
          query: "cold",
          filter: {
            kind: "any_of",
            children: [
              filter,
              linkLeaf({ ...constraint, direction: "incoming" }, "old"),
            ],
          },
        },
        "bge-base",
      ),
  );
  atlasRouter.updateLatestLocation();
  const route = relationshipSearchRoute(
    linkLeaf(constraint, "new"),
    undefined,
    atlasRouter,
  );
  if (route.to !== "/search") throw new Error("Expected Search");
  const search = decodeSearchStateFromParams(
    new URLSearchParams(stringifySearchParams(route.search)),
  );
  expect(linkClauses(search.filter).map((leaf) => leaf.relationship)).toEqual([
    { ...constraint, direction: "incoming" },
    constraint,
  ]);
  expect(search.query).toBe("cold");
  expect(search.filter).toMatchObject({
    kind: "all_of",
    children: [
      { kind: "any_of", children: [filter, expect.anything()] },
      expect.objectContaining({ kind: "relationship", relationship: constraint }),
    ],
  });
  expect(
    new URLSearchParams(stringifySearchParams(route.search)).get("search_profile"),
  ).toBe("bge-base");
});

it("opens a filtered Explore search from a record with the current model", () => {
  history.replaceState(null, "", "/records/items:dagger");
  atlasRouter.updateLatestLocation();
  const route = relationshipSearchRoute(
    { kind: "boolean_constant", value: false },
    "bge-base",
    atlasRouter,
  );
  expect(route.search).toEqual({
    search_profile: "bge-base",
    filter: expect.any(String),
  });
  expect(
    decodeSearchStateFromParams(
      new URLSearchParams(stringifySearchParams(route.search)),
    ),
  ).toMatchObject({
    ranking: "score",
    filter: { kind: "boolean_constant", value: false },
  });
});
