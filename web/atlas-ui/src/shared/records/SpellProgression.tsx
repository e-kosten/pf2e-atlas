import { useInfiniteQuery } from "@tanstack/react-query";
import { Button } from "antd";
import type { ReactNode } from "react";
import type {
  RecordNavigationView,
  SpellProgressionEntryView,
  SpellScheduleView,
} from "../../generated/atlas";
import {
  isArtifactGenerationChanged,
  referenceQueryMeta,
} from "../queries/referenceQueries";
import { LoadingStatus } from "../ui/LoadingStatus";
import { ProgressionError } from "./ProgressionError";
import { RecordBrowseLink } from "./RecordBrowseLink";
import { invalidProgressionResponse, loadProgression } from "./recordExploreQueries";

type ReferenceLink = (
  navigation: RecordNavigationView,
  label: string,
  occurrence: string,
) => ReactNode;
const spellAccessPool = { kind: "access", access_pool: "spell_access" } as const;

export function SpellProgressionResults({
  selection,
  generation,
  onReload,
  reloadLabel,
  renderReference,
}: {
  selection: RecordNavigationView;
  generation: string;
  onReload?: () => void;
  reloadLabel?: string;
  renderReference: ReferenceLink;
}) {
  const query = useInfiniteQuery({
    meta: referenceQueryMeta,
    queryKey: ["progression", generation, selection.record_key, "spell-access"],
    queryFn: async ({ signal, pageParam }) => {
      const { result } = await loadProgression(
        selection.record_key,
        generation,
        { kind: "pool", pool: spellAccessPool, offset: pageParam },
        signal,
      );
      if (result.kind !== "pool" || result.contents.kind !== "spell_access")
        throw invalidProgressionResponse();
      return result.contents.page;
    },
    initialPageParam: 0,
    getNextPageParam: (page) => page.next_offset ?? undefined,
    staleTime: Infinity,
    retry: false,
  });
  const pages = isArtifactGenerationChanged(query.error)
    ? []
    : (query.data?.pages ?? []);
  return (
    <>
      {pages
        .flatMap((page) => page.entries)
        .map((entry) => (
          <SpellProgressionEntry
            key={entry.id}
            entry={entry}
            renderReference={renderReference}
          />
        ))}
      {query.error && (
        <ProgressionError
          error={query.error}
          retry={() => void (query.data ? query.fetchNextPage() : query.refetch())}
          onReload={onReload}
          reloadLabel={reloadLabel}
        />
      )}
      {query.isPending && <LoadingStatus label="Loading spell access…" />}
      {query.hasNextPage && !query.error && (
        <Button
          loading={query.isFetchingNextPage}
          onClick={() => void query.fetchNextPage()}
        >
          More spell access
        </Button>
      )}
    </>
  );
}

function SpellProgressionEntry({
  entry,
  renderReference,
}: {
  entry: SpellProgressionEntryView;
  renderReference: ReferenceLink;
}) {
  const options = entry.options.map((option) => (
    <li key={option.id}>
      {renderReference(option.record.navigation, option.record.title, option.id)}
      {option.record.navigation.spell_rank != null && (
        <span> · Rank {option.record.navigation.spell_rank}</span>
      )}
      {option.level != null && <span> · Gained at level {option.level}</span>}
      {option.notes.map((note) => (
        <div key={note}>{note}</div>
      ))}
      {option.supporting_rule &&
        renderReference(option.supporting_rule, "Supporting rule", `${option.id}:rule`)}
    </li>
  ));
  return (
    <div className="record-progression__branch">
      <div className="record-progression__name">{entry.label}</div>
      <div className="record-progression__meta">
        {entry.notes.map((note) => (
          <div key={note}>{note}</div>
        ))}
        {entry.browse.map((browse) => (
          <div key={browse.label}>
            <RecordBrowseLink predicate={browse.predicate}>
              {browse.label}
            </RecordBrowseLink>
          </div>
        ))}
        {options.length > 1 ? (
          <details>
            <summary>Show spell options</summary>
            <ul>{options}</ul>
          </details>
        ) : options.length > 0 ? (
          <ul>{options}</ul>
        ) : null}
        {entry.schedule && (
          <details>
            <summary>Spell slots by character level</summary>
            <SlotSchedule
              schedule={entry.schedule}
              renderReference={(navigation, label, occurrence) =>
                renderReference(navigation, label, `${entry.id}:${occurrence}`)
              }
            />
          </details>
        )}
        {renderReference(entry.evidence, "Source rule", `${entry.id}:source`)}
      </div>
    </div>
  );
}

function SlotSchedule({
  schedule,
  renderReference,
}: {
  schedule: SpellScheduleView;
  renderReference: ReferenceLink;
}) {
  const ranks = Array.from(
    new Set(schedule.rows.flatMap((row) => row.cells.map((cell) => cell.rank))),
  );
  return (
    <>
      <div
        className="record-progression__schedule"
        role="region"
        aria-label="Spell slot schedule"
        // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- Keyboard users need access to the horizontal scroll area.
        tabIndex={0}
      >
        <table aria-label="Spell slots by character level">
          <thead>
            <tr>
              <th scope="col">Level</th>
              {ranks.map((rank) => (
                <th key={rank} scope="col">
                  {rank === 0 ? "Cantrips" : `Rank ${rank}`}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {schedule.rows.map((row) => (
              <tr key={row.level}>
                <th scope="row">{row.level}</th>
                {ranks.map((rank) => {
                  const cell = row.cells.find((entry) => entry.rank === rank);
                  return (
                    <td key={rank}>
                      {cell?.apparition != null
                        ? `${cell.slots ?? "?"}+${cell.apparition}`
                        : cell?.slots === null
                          ? "?"
                          : cell?.slots || "—"}
                      {cell?.qualification}
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {schedule.notes.map((note) => (
        <div key={note}>{note}</div>
      ))}
      {schedule.witnesses.map((witness) => (
        <div key={witness.navigation.record_key}>
          {renderReference(
            witness.navigation,
            witness.title,
            witness.navigation.record_key,
          )}
        </div>
      ))}
    </>
  );
}
