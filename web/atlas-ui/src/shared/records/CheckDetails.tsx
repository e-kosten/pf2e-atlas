import type { CheckDetailsView, InlineCheckDcView } from "../../generated/atlas";
import { ValueExplanation } from "../ui/ValueExplanation";
import { TraitBadge } from "./TraitBadge";

export function CheckDetails({
  label,
  details,
  inlineDc,
  current,
  iconOnly,
}: {
  label: string;
  details?: CheckDetailsView;
  inlineDc?: InlineCheckDcView;
  current: boolean;
  iconOnly: boolean;
}) {
  return (
    <ValueExplanation
      iconOnly={iconOnly}
      label={iconOnly ? `Details for ${label}` : "Check details"}
      title={label}
      content={
        <>
          {inlineDc && (
            <div>
              {inlineDc.values.map(({ alternative, printed, effective }) => (
                <div key={alternative}>
                  {current && effective !== null ? (
                    <>
                      DC {effective}
                      {effective !== printed && <> (printed {printed})</>}
                    </>
                  ) : (
                    <>
                      Printed DC {printed}
                      {current && " (adjusted DC unavailable)"}
                    </>
                  )}
                </div>
              ))}
              {current &&
                inlineDc.modifiers.map(({ source, label: name, value }) => (
                  <div key={source}>
                    {name} {value < 0 ? "−" : "+"}
                    {Math.abs(value)}
                  </div>
                ))}
            </div>
          )}
          {details && (
            <div className="check-details__traits">
              {details.traits.map((trait) => (
                <TraitBadge key={trait.value} trait={trait} />
              ))}
            </div>
          )}
        </>
      }
    >
      {label}
    </ValueExplanation>
  );
}
