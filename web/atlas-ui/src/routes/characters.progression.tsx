import { createFileRoute } from "@tanstack/react-router";
import { routeSearch } from "../app/routeSearch";
import { progressionLocation } from "../app/progressionLocation";
import { ProgressionPage } from "../features/progression/ProgressionPage";

export const Route = createFileRoute("/characters/progression")({
  ...routeSearch("progression"),
  staticData: { section: "characters" },
  component: Page,
});

function Page() {
  const search = Route.useSearch();
  return <ProgressionPage location={progressionLocation(search)} />;
}
