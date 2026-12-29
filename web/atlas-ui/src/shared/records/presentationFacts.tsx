import { AtlasTooltip } from "../ui/AtlasTooltip";
import { Button } from "antd";
import { CalculationTable } from "../ui/tables/CalculationTable";
import { ValueExplanation } from "../ui/ValueExplanation";
import type { ReactNode } from "react";
import type { FactView, NumberFactView } from "../../generated/atlas";
import { ReferenceValue } from "./ReferenceHelp";

export const bulkText = (value: number) => (value === 0.1 ? "L" : String(value));

export type FactValueRenderer = (value: ReactNode) => ReactNode;

/** Scalar facts render the label supplied by Rust; the token remains identity. */
export function scalarFactText(value: unknown): string {
  if (value && typeof value === "object" && "label" in value && "value" in value)
    return String(value.label);
  return String(value);
}

export function isEmptyFactValue(value: unknown): boolean {
  return (
    (typeof value === "string" && !value.trim()) ||
    (!!value &&
      typeof value === "object" &&
      "label" in value &&
      "value" in value &&
      typeof value.label === "string" &&
      !value.label.trim()) ||
    (Array.isArray(value) && value.length === 0)
  );
}
export function hasReadingFact<T>(
  fact: FactView<T>,
  { patch = false, required = false }: { patch?: boolean; required?: boolean } = {},
): boolean {
  if (fact.state === "not_applicable" || (patch && fact.state === "missing"))
    return false;
  return patch || required || fact.state !== "value" || !isEmptyFactValue(fact.value);
}
export function factText<T>(
  fact: FactView<T>,
  format: (value: T) => string = scalarFactText,
  { patch = false, required = false }: { patch?: boolean; required?: boolean } = {},
): string {
  if (patch && fact.state === "null") return "Cleared";
  if ((patch || required) && fact.state === "value" && isEmptyFactValue(fact.value))
    return "Empty";
  return fact.state === "value" && fact.value !== null
    ? format(fact.value)
    : fact.state === "not_applicable"
      ? ""
      : fact.state === "missing"
        ? "—"
        : `[${fact.state}]`;
}

function MissingFact({ label }: { label?: string }) {
  const explanation = label ? `${label} is unavailable.` : "Value is unavailable.";
  return (
    <AtlasTooltip title={explanation}>
      <Button
        type="text"
        size="small"
        className="record-missing"
        aria-label={explanation}
      >
        —
      </Button>
    </AtlasTooltip>
  );
}

export function NumberFact({
  fact,
  signed = false,
  unit = "",
  label,
  format: formatValue,
}: {
  fact: NumberFactView;
  signed?: boolean;
  unit?: string;
  label?: string;
  format?: (value: number) => string;
}) {
  const formatNumber =
    formatValue ?? ((value: number) => `${signed && value >= 0 ? "+" : ""}${value}`);
  const format = (value: number) => `${formatNumber(value)}${unit}`;
  const text = factText(fact, format);
  const adjustment = fact.adjustment;
  if (fact.state === "missing" && !adjustment) return <MissingFact label={label} />;
  if (!adjustment) return <>{text}</>;
  return (
    <ValueExplanation
      label={label ? `Show explanation for ${label}` : "Show value explanation"}
      title="Effective value"
      content={
        <CalculationTable
          label={`${label ?? "Value"} calculation`}
          valueLabel={label ?? "Value"}
          rows={[
            {
              key: "original",
              label: "Original",
              value: format(adjustment.authored),
            },
            ...adjustment.applied.map((modifier, index) => ({
              key: `applied-${index}`,
              label: modifier.label,
              value: `${modifier.value > 0 ? "+" : ""}${modifier.value}${unit}`,
              note: modifier.modifier_type,
            })),
            ...adjustment.suppressed.map((modifier, index) => ({
              key: `suppressed-${index}`,
              label: modifier.label,
              value: "—",
              note: `${modifier.value > 0 ? "+" : ""}${modifier.value}${unit} ${modifier.modifier_type} · Overridden`,
              muted: true,
            })),
            ...adjustment.notes.map((note, index) => ({
              key: `note-${index}`,
              label: note.label,
              value: "—",
              note: note.reason,
            })),
            { key: "effective", label: "Effective", value: text, total: true },
          ]}
        />
      }
    >
      {text}
    </ValueExplanation>
  );
}

export function FactLine<T>({
  label,
  fact,
  format,
  patch = false,
  required = false,
  renderValue,
}: {
  label: string;
  fact: FactView<T>;
  format?: (value: T) => string;
  patch?: boolean;
  required?: boolean;
  renderValue?: FactValueRenderer;
}) {
  if (!hasReadingFact(fact, { patch, required })) return null;
  const value =
    fact.state === "missing" ? (
      <MissingFact label={label} />
    ) : !format &&
      !isEmptyFactValue(fact.value) &&
      fact.state === "value" &&
      fact.value &&
      typeof fact.value === "object" &&
      "label" in fact.value &&
      "value" in fact.value ? (
      <ReferenceValue
        value={fact.value as import("../../generated/atlas").ReferenceValueView}
      />
    ) : (
      factText(fact, format, { patch, required })
    );
  return (
    <FactRow label={label}>
      {renderValue && fact.state !== "missing" ? renderValue(value) : value}
    </FactRow>
  );
}

export function FactRow({
  label,
  children,
}: {
  label: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="record-fact">
      <strong>{label}</strong> <span>{children}</span>
    </div>
  );
}

export function renderReferenceFact<T>({
  label,
  fact,
  format = scalarFactText,
  unit = "",
  optional = false,
  emptyLabel,
  renderValue,
}: {
  label: string;
  fact: FactView<T> | NumberFactView;
  format?: (value: T) => string;
  unit?: string;
  optional?: boolean;
  emptyLabel?: string;
  renderValue?: (value: T) => ReactNode;
}) {
  if (
    fact.state === "not_applicable" ||
    (optional && ["missing", "null"].includes(fact.state))
  )
    return null;
  const value = fact.value;
  if (
    fact.state === "value" &&
    (value === "" || (Array.isArray(value) && value.length === 0))
  )
    return emptyLabel ? <FactRow label={label}>{emptyLabel}</FactRow> : null;
  return (
    <FactRow label={label}>
      {fact.state === "value" && value !== null ? (
        "adjustment" in fact ? (
          <NumberFact
            fact={fact}
            label={label}
            format={(number) => format(number as T)}
            unit={unit}
          />
        ) : (
          <>{renderValue ? renderValue(value as T) : `${format(value as T)}${unit}`}</>
        )
      ) : (
        <span className="muted">Unavailable</span>
      )}
    </FactRow>
  );
}
export const ReferenceFact = renderReferenceFact;
