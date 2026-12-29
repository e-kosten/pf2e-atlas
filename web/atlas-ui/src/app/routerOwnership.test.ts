vi.mock("../routeTree.gen", () => {
  throw new Error("Importing a feature loaded the route registry.");
});

it("can load feature components and navigation without registering application routes", async () => {
  const [layout, encounter, reader, navigation] = await Promise.all([
    import("./AtlasLayout"),
    import("../features/encounters/EncounterDetailView"),
    import("../shared/records/RecordPresentation"),
    import("./navigation"),
  ]);
  expect(layout.AtlasLayout).toBeTypeOf("function");
  expect(encounter.EncounterDetailView).toBeTypeOf("function");
  expect(reader.RecordPresentation).toBeTypeOf("function");
  expect(navigation.navigateDestination).toBeTypeOf("function");
});
