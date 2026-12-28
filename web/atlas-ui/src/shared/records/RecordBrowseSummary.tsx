import { RecordEditionBadge } from "./RecordEditionBadge";
import { Button } from "antd";
import type { ReactNode } from "react";
import type {
  JournalPageSearchResultView,
  RecordSummaryView,
} from "../../generated/atlas";
import { RecordIdentityBadges } from "./RecordIdentityBadges";
import { RecordRarity } from "./RecordRarity";
import { useRecordResultLink } from "./useRecordResultLink";
export function RecordBrowseSummary({
  record,
  selected,
  disabled = false,
  onPreview,
  href,
  context,
  qualifiers,
  searchCard = false,
  previewOnEnter = false,
  journalPage,
  resultKey,
}: {
  record: RecordSummaryView;
  selected: boolean;
  disabled?: boolean;
  onPreview: (anchor: HTMLElement) => void;
  href?: string;
  context?: ReactNode;
  qualifiers?: string[];
  searchCard?: boolean;
  previewOnEnter?: boolean;
  journalPage?: JournalPageSearchResultView;
  resultKey?: string;
}) {
  const link = useRecordResultLink({
    recordKey: record.record_key,
    selected,
    disabled,
    href,
    previewOnEnter: journalPage !== undefined || previewOnEnter,
    onPreview,
  });
  const classification = [record.kind_label, record.level?.toString()]
    .filter(Boolean)
    .join(" ");
  const scenario = qualifiers === undefined ? record.creature_display : undefined;
  const source = record.publication ?? record.pack;
  const showSource =
    qualifiers === undefined &&
    source &&
    !(
      scenario?.scenario_context && scenario.uses.some(({ label }) => label === source)
    );
  const displayQualifiers = qualifiers ?? record.creature_display?.qualifiers ?? [];
  const metadata = journalPage
    ? [record.title]
    : [
        ...new Set(
          [
            scenario?.scenario_context,
            record.unit_price_label,
            showSource ? source : undefined,
            ...displayQualifiers,
          ].filter((value): value is string => Boolean(value)),
        ),
      ];
  return (
    <Button
      className={
        searchCard
          ? "reference-result__summary reference-result__summary--search"
          : "reference-result__summary"
      }
      styles={{
        root: {
          height: "auto",
          whiteSpace: "normal",
          alignItems: "stretch",
          gap: 7,
          padding: "14px var(--browse-pane-inset) 10px",
          // Include the parent's selection border inside the pane gutter.
          paddingInlineStart: "calc(var(--browse-pane-inset) - 3px)",
          borderRadius: 0,
          textAlign: "left",
          // The row owns hover and selection, including space beside the link.
          background: "transparent",
          color: selected ? "var(--selection-text)" : undefined,
        },
      }}
      {...link}
      data-result-key={resultKey}
      block
      color="default"
      variant="text"
      disabled={disabled}
    >
      <div className="reference-result__title">
        <strong>{journalPage?.title ?? record.title}</strong>{" "}
        <span>{journalPage?.category ?? classification}</span>
      </div>
      {(!searchCard || metadata.length > 0 || context) && (
        <div className="reference-result__metadata">
          {!journalPage && !searchCard && (
            <>
              <RecordRarity rarity={record.rarity} linked={false} />
              <RecordEditionBadge edition={record.edition} />
            </>
          )}
          {searchCard
            ? metadata.length > 0 && <span>{metadata.join(" · ")}</span>
            : metadata.map((value) => <span key={value}>{value}</span>)}
          {!journalPage && context && <span>{context}</span>}
        </div>
      )}
      {!journalPage && (
        <RecordIdentityBadges
          identity={searchCard ? record : { traits: record.traits }}
          linked={false}
          className="reference-result__traits"
        />
      )}
    </Button>
  );
}
