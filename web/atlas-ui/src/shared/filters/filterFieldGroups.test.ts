import { editorFixture, fieldFixture } from "../../test/fixtures";
import { filterFieldGroups, type FieldMenuContext } from "./filterFieldGroups";
import { RELATED_CONDITION } from "./queryBuilder";

function menu(): FieldMenuContext {
  const editor = editorFixture([
    fieldFixture("spell.defense.save", "string", "Authored save"),
    fieldFixture("spell.damage", "collection", "Authored damage"),
    fieldFixture("spell.duration_text", "string", "Authored duration"),
    fieldFixture("spell.saving_throws", "set", "Saving throws"),
    fieldFixture("spell.damage_types", "set", "Damage types"),
    fieldFixture("spell.duration.minutes", "number", "Duration"),
    fieldFixture("campaign_feature.category", "string", "Feature category"),
    {
      ...fieldFixture("embedded.items[].kind"),
      scope: "embedded.items",
      path: "kind",
      choices: ["item"],
    },
  ]);
  const fields = editor.groups[0].fields;
  for (const field of fields.slice(0, 3)) field.existing_only = true;
  fields[6].contextual_label = { menu: "Category", row: "Feature category" };
  return {
    editor,
    scope: null,
    narrowFields: false,
    relatedTarget: false,
    allowRecordLinks: false,
    allowProgressionFrom: false,
  };
}
it("offers normalized spell fields and keeps each authored condition editable in its own row", () => {
  const context = menu();
  const options = filterFieldGroups(context, true).flatMap((group) => group.options);
  expect(options.map((option) => option.value)).toEqual([
    "spell.saving_throws",
    "spell.damage_types",
    "spell.duration.minutes",
    "campaign_feature.category",
    RELATED_CONDITION,
  ]);
  expect(options[3]).toMatchObject({ label: "Category", rowLabel: "Feature category" });
  const excluded = new Set(
    context.editor.groups[0].fields.map((field) => field.definition.id),
  );
  for (const id of ["spell.defense.save", "spell.damage", "spell.duration_text"]) {
    expect(
      filterFieldGroups(context, false, id, excluded).flatMap((group) =>
        group.options.map((option) => option.value),
      ),
    ).toEqual([id, RELATED_CONDITION]);
  }
});
it("retains a nested related Kind on replacement while suppressing it for insertion", () => {
  const context = { ...menu(), scope: "embedded.items", relatedTarget: true };
  expect(filterFieldGroups(context, true)).toEqual([]);
  expect(
    filterFieldGroups(context, false, "embedded.items[].kind")[0]?.options[0]?.value,
  ).toEqual("embedded.items[].kind");
});
