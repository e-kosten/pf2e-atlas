import { useRouterState } from "@tanstack/react-router";
import { useAtlasRouter } from "../../app/router";
import {
  directorySearch,
  type DirectoryKind,
  type DirectoryInput,
} from "../../app/routeSearch";
import { listsDestination, encountersDestination } from "../../app/destinations";
import { savedTagOptions } from "../../shared/savedTags";
import { useDirectoryPosition } from "./useDirectoryPosition";
import { DirectoryToolbar } from "./DirectoryToolbar";

type Row = { name: string; tags: string[]; archived: boolean };

export function useDirectory<T extends Row>(
  kind: DirectoryKind,
  rows: T[] | undefined,
) {
  const router = useAtlasRouter();
  const search = useRouterState({ router, select: (state) => state.location.search });
  const state = directorySearch(kind, search);
  const position = useDirectoryPosition(kind, state, !!rows);
  function change(next: Required<DirectoryInput>) {
    const destination =
      kind === "lists" ? listsDestination(next) : encountersDestination(next);
    position.reset(destination.search);
    void router.navigate({
      ...destination,
      replace: state.view === next.view,
      resetScroll: false,
    });
  }
  const scoped = (rows ?? []).filter(
    (row) => state.view === "all" || row.archived === (state.view === "archived"),
  );
  const name = state.query.toLocaleLowerCase();
  const filtering = !!(name || state.include.length || state.exclude.length);
  const visible = scoped.filter(
    (row) =>
      row.name.toLocaleLowerCase().includes(name) &&
      (!state.include.length || row.tags.some((tag) => state.include.includes(tag))) &&
      !row.tags.some((tag) => state.exclude.includes(tag)),
  );
  const total = scoped.length.toLocaleString();
  const noun = scoped.length === 1 ? kind.slice(0, -1) : kind;
  const scope = state.view === "all" ? "" : state.view + " ";
  const summary = rows ? (
    filtering ? (
      "Matches " + visible.length.toLocaleString() + " of " + total
    ) : (
      total + " " + scope + noun
    )
  ) : (
    <br aria-hidden="true" />
  );
  const empty = filtering
    ? "No " + kind + " match these filters"
    : state.view === "archived"
      ? "No archived " + kind + "."
      : kind === "lists"
        ? state.view === "all"
          ? "No saved lists. Create a list to collect records."
          : "No active lists. Create a list or view archived lists."
        : state.view === "all"
          ? "No encounters. Create an encounter to get started."
          : "No active encounters. Create an encounter to get started.";
  return {
    visible,
    summary,
    empty,
    page: {
      scrollRef: position.scrollRef,
      onScroll: position.onScroll,
      toolbar: (
        <DirectoryToolbar
          kind={kind}
          state={state}
          tags={savedTagOptions(scoped)}
          change={change}
          tabs={position.tabs}
        />
      ),
    },
    focus: position.focus,
  };
}
