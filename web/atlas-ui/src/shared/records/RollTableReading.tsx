import { useRouter } from "@tanstack/react-router";
import { referenceRecordTarget } from "./recordReferenceDestination";
import { recordSelection } from "./recordDetailQuery";
import { useSourceSectionRendering } from "./SourceSectionSelectionContext";
import { referenceQueryMeta } from "../queries/referenceQueries";
import { LoadingStatus } from "../ui/LoadingStatus";
import { ErrorNotice } from "../feedback/ErrorNotice";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import { recordDestination } from "../../app/destinations";
import { Button, Space, Table, Typography } from "antd";
import { useInfiniteQuery } from "@tanstack/react-query";
import {
  type MouseEvent,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { getEmbeddedReading } from "../../api/atlasApi";
import type {
  EmbeddedReadingEntryView,
  EmbeddedReadingSelection,
  RecordNavigationView,
  RollTablePresentationView,
  TableRollView,
} from "../../generated/atlas";
import { PreparedContent, type RecordReferenceHandler } from "./PreparedContent";
import type { EmbeddedReadingContext } from "./EmbeddedAbilityReading";
import { TableRollControl } from "./TableRollControl";
import "../../styles/ui/roll-table.css";
function address(navigation: RecordNavigationView) {
  return JSON.stringify(navigation.embedded_path);
}
export function RollTableReading({
  table,
  selection,
  context,
  onReference,
}: {
  table: RollTablePresentationView;
  selection: RecordNavigationView;
  context: EmbeddedReadingContext;
  onReference: RecordReferenceHandler;
}) {
  const [result, setResult] = useState<TableRollView>();
  const [highlight, setHighlight] = useState<string[]>([]);
  const includeSectionRendering = useSourceSectionRendering(context.parent.record_key);
  const reading = useInfiniteQuery({
    meta: referenceQueryMeta,
    queryKey: [
      "embedded-reading",
      context.generation,
      selection.record_key,
      "table-results",
      includeSectionRendering,
    ],
    initialPageParam: {
      kind: "table_results",
      cursor: null,
    } as EmbeddedReadingSelection,
    queryFn: ({ pageParam, signal }) =>
      getEmbeddedReading(
        {
          parent: { record_key: context.parent.record_key },
          artifact_generation: context.generation,
          selection: pageParam,
          ...(includeSectionRendering ? { include_section_rendering: true } : {}),
        },
        signal,
      ),
    getNextPageParam: (last) =>
      last.next
        ? ({ kind: "table_results", cursor: last.next } as EmbeddedReadingSelection)
        : undefined,
    staleTime: Infinity,
    retry: false,
  });
  const highlightTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(highlightTimer.current), []);
  const receiveResult = useCallback((next: TableRollView | undefined) => {
    setResult(next);
    setHighlight(next?.matches.map((match) => address(match.navigation)) ?? []);
    window.clearTimeout(highlightTimer.current);
    if (next) highlightTimer.current = window.setTimeout(() => setHighlight([]), 2400);
  }, []);
  const entries = reading.data?.pages.flatMap((page) => page.entries) ?? [];
  const rowsByAddress = useMemo(
    () =>
      new Map(table.results.value?.map((row) => [address(row.link.navigation), row])),
    [table.results.value],
  );
  const availability = reading.data?.pages[0]?.availability ?? table.results.state;
  const matches = result?.matches ?? [];
  const data = entries.map((entry) => ({
    entry,
    row: rowsByAddress.get(address(entry.navigation)),
  }));
  return (
    <Space orientation="vertical" size="middle" style={{ width: "100%" }}>
      <TableRollControl
        selection={recordSelection({
          ...selection,
          field: null,
          passage: null,
          spell_rank: undefined,
        })}
        artifactGeneration={context.generation}
        formula={table.formula.value}
        resultsAvailable={availability === "value"}
        rollNote={table.roll_note}
        onResult={receiveResult}
      />
      {matches.map((match) => (
        <section key={address(match.navigation)} className="roll-table-result-summary">
          <strong>{match.title}</strong>
          <TableResultContent
            entry={match}
            authoredName={rowsByAddress.get(address(match.navigation))?.authored_name}
            onReference={onReference}
          />
        </section>
      ))}
      <Table
        dataSource={data}
        rowKey={(row) => address(row.entry.navigation)}
        pagination={false}
        size="middle"
        locale={{
          emptyText: reading.isPending ? (
            <LoadingStatus label="Loading results…" />
          ) : reading.isError ? (
            "Results unavailable"
          ) : availability === "value" ? (
            <Typography.Text type="secondary">No results.</Typography.Text>
          ) : (
            <Typography.Text type="secondary">
              Table results unavailable
            </Typography.Text>
          ),
        }}
        loading={{ spinning: reading.isFetching && entries.length === 0, delay: 300 }}
        rowClassName={(row) =>
          highlight.includes(address(row.entry.navigation))
            ? "roll-table-result--highlight"
            : ""
        }
        columns={[
          {
            title: "Range",
            width: 64,
            onCell: () => ({ style: { verticalAlign: "top" } }),
            render: (_, { row }) => {
              const range = row?.range.value;
              return range
                ? range[0] === range[1]
                  ? String(range[0])
                  : `${range[0]}–${range[1]}`
                : "Unavailable";
            },
          },
          {
            title: "Result",
            onCell: () => ({ style: { verticalAlign: "top" } }),
            render: (_, { entry, row }) => (
              <TableResultContent
                entry={entry}
                authoredName={row?.authored_name}
                onReference={onReference}
              />
            ),
          },
        ]}
      />
      {reading.isError && (
        <ErrorNotice
          error={reading.error}
          title="Couldn’t load table results."
          action={<Button onClick={() => void reading.refetch()}>Retry</Button>}
        />
      )}
      {reading.hasNextPage && (
        <Button
          loading={reading.isFetchingNextPage}
          onClick={() => void reading.fetchNextPage()}
        >
          Load more results
        </Button>
      )}
    </Space>
  );
}
function TableResultContent({
  entry,
  authoredName,
  onReference,
}: {
  entry: EmbeddedReadingEntryView;
  authoredName?: string;
  onReference: RecordReferenceHandler;
}) {
  const atlasRouter = useRouter();
  const targets = entry.relationships.flatMap((link) => {
    const target = referenceRecordTarget(link.destination);
    return link.kind === "TableResult" && target ? [target] : [];
  });
  const singleTarget = targets.length === 1 ? targets[0] : undefined;
  const descriptionLabel =
    !authoredName && singleTarget ? simpleResultLabel(entry) : undefined;
  const label = authoredName ?? descriptionLabel;
  function linkProps(target: RecordNavigationView) {
    return {
      href: destinationHref(
        recordDestination({ recordKey: target.record_key, selection: target }),
        atlasRouter,
      ),
      onClick: (event: MouseEvent<HTMLElement>) => {
        if (!isPrimaryActivation(event)) return;
        event.preventDefault();
        onReference(target.record_key, event.currentTarget, target);
      },
    };
  }
  return (
    <>
      {singleTarget && label ? (
        <Typography.Link {...linkProps(singleTarget)}>{label}</Typography.Link>
      ) : (
        authoredName
      )}
      {!descriptionLabel &&
        entry.content.map((content, index) => (
          <PreparedContent
            key={index}
            content={content}
            relationships={entry.relationships}
            onReference={onReference}
          />
        ))}
      {!(singleTarget && label) &&
        targets.map((target, index) => (
          <Button key={index} type="link" {...linkProps(target)}>
            Open record
          </Button>
        ))}
    </>
  );
}
// Plain table labels become the reference link itself. Rich prose keeps its existing renderer.
function simpleResultLabel(entry: EmbeddedReadingEntryView): string | undefined {
  if (entry.content.length !== 1) return undefined;
  const body = entry.content[0].body;
  if (body.kind === "plain") return body.text.trim() || undefined;
  if (body.kind !== "html" || body.controls.length > 0) return undefined;
  const parsed = new DOMParser().parseFromString(body.html, "text/html").body;
  if (
    Array.from(parsed.querySelectorAll("*")).some(
      (element) => element.tagName !== "P" && element.tagName !== "SPAN",
    )
  )
    return undefined;
  const label = parsed.textContent?.trim();
  return label && label.length <= 160 ? label : undefined;
}
