import { Button } from "antd";
import { ChevronLeft, ChevronRight } from "lucide-react";
import { useRef, useState } from "react";
import type { SearchPageView } from "../../generated/atlas";
import { literalInputProps } from "../ui/forms/literalInputProps";
import { totalPages } from "./pageMetrics";

/** Keep the displayed number and keyboard focus stable during page requests. */
export function PageNavigation({
  page,
  label,
  pending,
  disabled = false,
  onChange,
}: {
  page: SearchPageView;
  label?: string;
  pending: boolean;
  disabled?: boolean;
  onChange: (number: number) => void;
}) {
  const pageLabel = label ? `${label} page` : "page";
  const pageCount = totalPages(page);
  return (
    <div
      className="pager__navigation"
      role="group"
      aria-label={label ? `${label} pages` : "Result pages"}
    >
      <Button
        aria-label={`Previous ${pageLabel}`}
        aria-disabled={pending || page.number <= 1 || undefined}
        tabIndex={page.number <= 1 ? -1 : undefined}
        size="small"
        disabled={disabled}
        icon={<ChevronLeft size={15} />}
        onClick={() => {
          if (!pending && page.number > 1) onChange(page.number - 1);
        }}
        type="text"
      />
      <PageJump
        pageLabel={pageLabel}
        disabled={disabled}
        pending={pending}
        displayedPageNumber={page.number}
        onPageChange={onChange}
        pageCount={pageCount}
      />
      <Button
        aria-label={`Next ${pageLabel}`}
        aria-disabled={pending || !page.has_more || undefined}
        tabIndex={!page.has_more ? -1 : undefined}
        size="small"
        disabled={disabled}
        icon={<ChevronRight size={15} />}
        onClick={() => {
          if (!pending && page.has_more) onChange(page.next_page ?? page.number + 1);
        }}
        type="text"
      />
    </div>
  );
}

type PageJumpProps = {
  pageLabel: string;
  disabled: boolean;
  pending: boolean;
  displayedPageNumber: number;
  pageCount: bigint;
  onPageChange: (page: number) => void;
};

function PageJump({
  pageLabel,
  disabled,
  pending,
  displayedPageNumber,
  pageCount,
  onPageChange,
}: PageJumpProps) {
  const pageCountNumber =
    pageCount > BigInt(Number.MAX_SAFE_INTEGER)
      ? Number.MAX_SAFE_INTEGER
      : Number(pageCount);
  const [draft, setDraft] = useState<{ page: number; value: string }>();
  const cancelingBlur = useRef(false);
  if (draft && (pending || displayedPageNumber !== draft.page)) setDraft(undefined);

  function commitPageDraft() {
    if (disabled || pending || !draft) return;
    setDraft(undefined);
    const parsedPage = Number.parseInt(draft.value, 10);
    if (!Number.isFinite(parsedPage) || parsedPage < 1) return;
    const nextPage = Math.min(pageCountNumber, parsedPage);
    if (nextPage !== displayedPageNumber) onPageChange(nextPage);
  }

  return (
    <label className="page-jump">
      <span className="sr-only">Current {pageLabel}</span>
      <input
        {...literalInputProps}
        aria-label={`Current ${pageLabel}`}
        className="inline-editable"
        disabled={disabled}
        readOnly={pending}
        inputMode="numeric"
        max={pageCountNumber}
        min={1}
        onBlur={() => {
          if (!cancelingBlur.current) commitPageDraft();
        }}
        onChange={(event) =>
          setDraft({ page: displayedPageNumber, value: event.target.value })
        }
        onKeyDown={(event) => {
          if (event.key === "Enter") {
            event.preventDefault();
            commitPageDraft();
          }
          if (event.key === "Escape") {
            event.preventDefault();
            setDraft(undefined);
            cancelingBlur.current = true;
            event.currentTarget.blur();
            cancelingBlur.current = false;
          }
        }}
        pattern="[0-9]*"
        type="text"
        value={draft?.value ?? displayedPageNumber}
      />
      <span>/ {pageCount.toLocaleString()}</span>
    </label>
  );
}
