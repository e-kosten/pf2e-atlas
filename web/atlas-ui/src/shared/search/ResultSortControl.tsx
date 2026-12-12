import { AtlasTooltip, hasActiveTooltip } from "../ui/AtlasTooltip";
import {
  ArrowDownOutlined,
  ArrowUpOutlined,
  CloseOutlined,
  DownOutlined,
  CheckOutlined,
  CopyOutlined,
  PlusOutlined,
  ReloadOutlined,
} from "@ant-design/icons";
import { Button, Popover, Select, Tooltip, Typography, theme } from "antd";
import type { GetRef } from "antd";
import { useEffect, useRef, useState } from "react";
import type {
  ResultSort,
  SortDirection,
  SortField,
  SortRule,
} from "../../generated/atlas";
import {
  effectiveResultSort,
  INVALID_SORT_SEED,
  isResultSortError,
  parseRandomSeed,
  type SearchFormState,
} from "../filters/searchState";
import { EditableCommitField } from "../ui/forms/EditableCommitField";
import "../../styles/ui/result-sort.css";

const FIELDS: { value: SortField; label: string; short: string }[] = [
  { value: "name", label: "Name", short: "Name" },
  { value: "level", label: "Level / Rank", short: "Level" },
  { value: "unit_price", label: "Unit price", short: "Price" },
];

function newSeed(previous?: number): number {
  const seed = crypto.getRandomValues(new Uint32Array(1))[0];
  return seed === previous ? (seed + 1) >>> 0 : seed;
}

function ruleLabel(rule: SortRule): string {
  return `${FIELDS.find((field) => field.value === rule.field)!.short} ${rule.direction === "asc" ? "↑" : "↓"}`;
}

export function ResultSortControl({
  search,
  setSearch,
  surface = "search",
  disabled = false,
  compact = false,
}: {
  search: SearchFormState;
  setSearch: (next: SearchFormState) => void;
  surface?: "search" | "saved_list";
  disabled?: boolean;
  compact?: boolean;
}) {
  const sort = effectiveResultSort(search, surface);
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const escapeIntent = useRef<KeyboardEvent | null>(null);
  const fieldRefs = useRef(new Map<SortField, GetRef<typeof Select>>());
  const summary =
    sort.kind === "attributes"
      ? sort.rules.map(ruleLabel).join(", ")
      : sort.kind === "saved_order"
        ? "Saved order"
        : sort.kind === "random"
          ? "Random"
          : "Relevance";
  function commit(next?: ResultSort) {
    setSearch({
      ...search,
      sort: next,
      filterError: isResultSortError(search.filterError) ? null : search.filterError,
    });
  }
  function updateRules(rules: SortRule[]) {
    commit(rules.length ? { kind: "attributes", rules } : undefined);
  }
  function close() {
    setOpen(false);
    requestAnimationFrame(() => trigger.current?.focus({ preventScroll: true }));
  }
  const modes = [
    ...(surface === "saved_list"
      ? [{ value: "saved_order", label: "Saved order" }]
      : search.query.trim() || search.similarSeed
        ? [{ value: "relevance", label: "Relevance" }]
        : []),
    { value: "attributes", label: "By field" },
    { value: "random", label: "Random" },
  ];
  return (
    <div className="result-sort">
      <Popover
        trigger="click"
        placement="bottom"
        arrow={false}
        open={open && !disabled}
        onOpenChange={(next) => {
          if (!next && escapeIntent.current) close();
          else setOpen(next);
        }}
        styles={{ root: { maxWidth: "calc(100vw - 24px)" } }}
        content={
          <section
            className="result-sort__popover"
            role="dialog"
            aria-label="Sort results"
            onKeyDownCapture={(event) => {
              if (
                event.key !== "Escape" ||
                event.defaultPrevented ||
                event.nativeEvent.isComposing
              )
                return;
              const target = event.target;
              // A Select can retain its Escape registration during the leave
              // animation after selection. Its closed combobox can dismiss Sort
              // once there is no live tooltip in this popover.
              if (
                target instanceof HTMLInputElement &&
                event.currentTarget.contains(target) &&
                target.getAttribute("role") === "combobox" &&
                target.getAttribute("aria-expanded") === "false" &&
                !hasActiveTooltip(event.currentTarget)
              ) {
                event.preventDefault();
                event.stopPropagation();
                close();
                return;
              }
              // Ant arbitrates Escape at window bubble. Restore the opener only
              // when this Popover receives the close, leaving nested menus alone.
              const key = event.nativeEvent;
              escapeIntent.current = key;
              setTimeout(() => {
                if (escapeIntent.current === key) escapeIntent.current = null;
              }, 0);
            }}
          >
            <div className="result-sort__mode">
              <Typography.Text strong>Order</Typography.Text>
              <Select
                aria-label="Sort mode"
                value={
                  modes.some((mode) => mode.value === sort.kind) ? sort.kind : undefined
                }
                placeholder="Choose order"
                options={modes}
                onSelect={(kind) => {
                  if (kind === "attributes")
                    commit(
                      sort.kind === "attributes"
                        ? sort
                        : {
                            kind: "attributes",
                            rules: [{ field: "name", direction: "asc" }],
                          },
                    );
                  else if (kind === "random")
                    commit(
                      sort.kind === "random"
                        ? sort
                        : { kind: "random", seed: newSeed() },
                    );
                  else commit({ kind: kind as "relevance" | "saved_order" });
                }}
              />
            </div>
            {sort.kind === "attributes" && (
              <>
                {sort.rules.map((rule, index) => (
                  <div className="result-sort__rule" key={rule.field}>
                    <Typography.Text strong className="result-sort__rule-label">
                      {index === 0 ? "Sort by" : "Then by"}
                    </Typography.Text>
                    <Select
                      ref={(node) => {
                        if (node) fieldRefs.current.set(rule.field, node);
                        else fieldRefs.current.delete(rule.field);
                      }}
                      aria-label={`Sort field ${index + 1}`}
                      value={rule.field}
                      options={FIELDS.map((field) => ({
                        value: field.value,
                        label: field.label,
                        disabled: sort.rules.some(
                          (other, otherIndex) =>
                            otherIndex !== index && other.field === field.value,
                        ),
                      }))}
                      onSelect={(field) => {
                        updateRules(
                          sort.rules.map((other, otherIndex) =>
                            otherIndex === index ? { ...other, field } : other,
                          ),
                        );
                        requestAnimationFrame(() =>
                          fieldRefs.current.get(field)?.focus(),
                        );
                      }}
                    />
                    <Select
                      aria-label={`Sort direction ${index + 1}`}
                      value={rule.direction}
                      options={[
                        {
                          value: "asc",
                          label: rule.field === "name" ? "A–Z" : "Low to high",
                        },
                        {
                          value: "desc",
                          label: rule.field === "name" ? "Z–A" : "High to low",
                        },
                      ]}
                      onSelect={(direction: SortDirection) =>
                        updateRules(
                          sort.rules.map((other, otherIndex) =>
                            otherIndex === index ? { ...other, direction } : other,
                          ),
                        )
                      }
                    />
                    <div className="result-sort__rule-actions">
                      <AtlasTooltip title={`Move sort rule ${index + 1} up`}>
                        <Button
                          aria-label={`Move sort rule ${index + 1} up`}
                          icon={<ArrowUpOutlined />}
                          disabled={index === 0}
                          onClick={() => {
                            const rules = [...sort.rules];
                            [rules[index - 1], rules[index]] = [
                              rules[index],
                              rules[index - 1],
                            ];
                            updateRules(rules);
                          }}
                        />
                      </AtlasTooltip>
                      <AtlasTooltip title={`Move sort rule ${index + 1} down`}>
                        <Button
                          aria-label={`Move sort rule ${index + 1} down`}
                          icon={<ArrowDownOutlined />}
                          disabled={index === sort.rules.length - 1}
                          onClick={() => {
                            const rules = [...sort.rules];
                            [rules[index + 1], rules[index]] = [
                              rules[index],
                              rules[index + 1],
                            ];
                            updateRules(rules);
                          }}
                        />
                      </AtlasTooltip>
                      <AtlasTooltip title={`Remove sort rule ${index + 1}`}>
                        <Button
                          aria-label={`Remove sort rule ${index + 1}`}
                          icon={<CloseOutlined />}
                          onClick={() =>
                            updateRules(
                              sort.rules.filter(
                                (_, otherIndex) => otherIndex !== index,
                              ),
                            )
                          }
                        />
                      </AtlasTooltip>
                    </div>
                  </div>
                ))}
                <Button
                  aria-label="Add another sort"
                  icon={<PlusOutlined />}
                  disabled={sort.rules.length >= FIELDS.length}
                  onClick={() => {
                    const field = FIELDS.find(
                      (candidate) =>
                        !sort.rules.some((rule) => rule.field === candidate.value),
                    );
                    if (field)
                      updateRules([
                        ...sort.rules,
                        { field: field.value, direction: "asc" },
                      ]);
                  }}
                >
                  Add another sort
                </Button>
              </>
            )}
            {sort.kind === "random" && (
              <>
                <SeedField
                  active={open && !disabled}
                  seed={sort.seed}
                  onCommit={(seed) => commit({ kind: "random", seed })}
                  onCancel={close}
                  onShuffle={() => commit({ kind: "random", seed: newSeed(sort.seed) })}
                />
              </>
            )}
          </section>
        }
      >
        <Button
          ref={trigger}
          size="small"
          type={compact ? "text" : "default"}
          disabled={disabled}
          className="result-sort__trigger"
          aria-label={`Sort: ${summary}`}
          aria-expanded={open && !disabled}
          title={`Sort: ${summary}`}
        >
          {!compact && <span>Sort:</span>}
          <span className="result-sort__summary">
            {sort.kind === "attributes" ? ruleLabel(sort.rules[0]) : summary}
          </span>
          {sort.kind === "attributes" && sort.rules.length > 1 && (
            <span>+{sort.rules.length - 1}</span>
          )}
          {compact && <DownOutlined aria-hidden="true" />}
        </Button>
      </Popover>
    </div>
  );
}

function SeedField({
  active,
  seed,
  onCommit,
  onCancel,
  onShuffle,
}: {
  active: boolean;
  seed: number;
  onCommit: (seed: number) => void;
  onCancel: () => void;
  onShuffle: () => void;
}) {
  const { token } = theme.useToken();
  const [error, setError] = useState<{ seed: number; message: string } | null>(null);
  const [copyTooltipOpen, setCopyTooltipOpen] = useState(false);
  const [copyState, setCopyState] = useState<{
    seed: number;
    status: "idle" | "copied" | "failed";
    request: object | null;
  }>({ seed, status: "idle", request: null });
  // Retire feedback and pending actions even when a seed later returns to an old value.
  if (copyState.seed !== seed) setCopyState({ seed, status: "idle", request: null });
  const copyStatus = copyState.seed === seed ? copyState.status : "idle";
  useEffect(() => {
    if (copyStatus !== "copied") return;
    const request = copyState.request;
    const timeout = window.setTimeout(() => {
      setCopyState((current) =>
        current.seed === seed && current.request === request
          ? { ...current, status: "idle" }
          : current,
      );
      setCopyTooltipOpen(false);
    }, 1500);
    return () => window.clearTimeout(timeout);
  }, [copyStatus, copyState.request, seed]);
  async function copySeed() {
    const request = {};
    setCopyState({ seed, status: "idle", request });
    let status: "copied" | "failed";
    try {
      await navigator.clipboard.writeText(String(seed));
      status = "copied";
    } catch {
      status = "failed";
    }
    setCopyState((current) =>
      current.seed === seed && current.request === request
        ? { ...current, status }
        : current,
    );
  }
  return (
    <div className="result-sort__seed">
      <Typography.Text strong>Seed</Typography.Text>
      <div className="result-sort__seed-controls">
        <EditableCommitField
          className="result-sort__seed-input"
          ariaLabel="Random seed"
          value={String(seed)}
          inputMode="numeric"
          blurOnEnter={false}
          suffix={
            <Tooltip
              title={copyStatus === "copied" ? "Copied" : "Copy seed"}
              trigger={["hover", "focus"]}
              fresh
              open={active && (copyStatus === "copied" || copyTooltipOpen)}
              onOpenChange={setCopyTooltipOpen}
            >
              <Button
                aria-label="Copy seed"
                type="text"
                size="small"
                disabled={error?.seed === seed}
                styles={{
                  icon: { pointerEvents: "none" },
                  root: {
                    marginBlock:
                      (token.fontSize * token.lineHeight - token.controlHeightSM) / 2,
                  },
                }}
                icon={copyStatus === "copied" ? <CheckOutlined /> : <CopyOutlined />}
                onMouseDown={(event) => {
                  event.stopPropagation();
                  event.currentTarget.focus({ preventScroll: true });
                }}
                onClick={() => void copySeed()}
              />
            </Tooltip>
          }
          onCancel={() => {
            setError(null);
            onCancel();
          }}
          onCommit={(value) => {
            const parsed = parseRandomSeed(value);
            if (parsed === null) {
              setError({ seed, message: INVALID_SORT_SEED });
              return;
            }
            setError(null);
            onCommit(parsed);
          }}
        />
        <Button aria-label="Shuffle" icon={<ReloadOutlined />} onClick={onShuffle}>
          Shuffle
        </Button>
      </div>
      <span className="sr-only" role="status">
        {copyStatus === "copied" ? "Seed copied" : ""}
      </span>
      {copyStatus === "failed" && (
        <Typography.Text type="danger" role="alert">
          Unable to copy seed. Select and copy it.
        </Typography.Text>
      )}
      {error?.seed === seed && (
        <Typography.Text type="danger" role="alert">
          {error.message}
        </Typography.Text>
      )}
    </div>
  );
}
