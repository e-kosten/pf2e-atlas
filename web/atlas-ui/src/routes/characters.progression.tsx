import { createFileRoute } from "@tanstack/react-router";
import { routeSearch } from "../app/routeSearch";
import { ProgressionPage } from "../features/progression/ProgressionPage";

export const Route = createFileRoute("/characters/progression")({
  ...routeSearch("progression"),
  staticData: { section: "characters" },
  component: ProgressionPage,
});
