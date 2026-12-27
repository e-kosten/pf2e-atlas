import { recordCaptions } from "./progressionRecordIdentity";
import { rootNavigation } from "./useReferenceReading";
import type { ProgressionRecordIdentityView } from "../../generated/atlas";

const label = "Reactive Strike";
const action = (key: string, source: string) => ({
  label,
  navigation: rootNavigation(key),
  identity: {
    kind: "Action",
    source,
    category: "other",
  } satisfies ProgressionRecordIdentityView,
});
const player = action("action:player", "Player Core");
const monster = action("action:monster", "Monster Core");
const feature = {
  label,
  navigation: rootNavigation("classfeatures:reactive"),
  identity: {
    kind: "Class Feature",
    source: "Player Core",
    category: "class_feature",
  } satisfies ProgressionRecordIdentityView,
};

it("adds publication only when the loaded records still collide by kind", () => {
  expect(recordCaptions([player, player])(player)).toBeUndefined();
  expect(recordCaptions([player], feature)(player)).toEqual({
    text: "Action",
    disambiguates: true,
  });
  const mixed = recordCaptions([player, feature, monster]);
  expect(mixed(player)).toEqual({ text: "Action · Player Core", disambiguates: true });
  expect(mixed(monster)).toEqual({
    text: "Action · Monster Core",
    disambiguates: true,
  });
  expect(mixed(feature)).toEqual({ text: "Class Feature", disambiguates: true });
});
it("leaves homogeneous rows alone and distinguishes a mixed group with different names", () => {
  const second = { ...monster, label: "Aid" };
  expect(recordCaptions([player, second])(second)).toBeUndefined();
  expect(recordCaptions([feature, second])(second)).toEqual({
    text: "Action",
    disambiguates: false,
  });
});
