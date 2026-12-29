import { useRouter } from "@tanstack/react-router";
import { AtlasTooltip } from "../ui/AtlasTooltip";
import { destinationHref, isPrimaryActivation } from "../../app/navigation";
import { recordDestination } from "../../app/destinations";
import { Button } from "antd";
import { Layers } from "lucide-react";
import type {
  EffectReferenceLabelView,
  RecordNavigationView,
} from "../../generated/atlas";
import type { RecordReferenceHandler } from "./PreparedContent";
/** The server chooses labels from source facts; this control only renders them. */
export function EffectReferenceLink({
  label,
  target,
  onReference,
}: {
  label: EffectReferenceLabelView;
  target: RecordNavigationView;
  onReference: RecordReferenceHandler;
}) {
  const atlasRouter = useRouter();
  return (
    <AtlasTooltip title={label.title} suspendWhileExpanded>
      <Button
        type="link"
        size="small"
        className="effect-reference-link"
        icon={<Layers size={13} aria-hidden="true" />}
        aria-label={`Preview ${label.title}`}
        href={destinationHref(
          recordDestination({
            recordKey: target.record_key,
            selection: target,
          }),
          atlasRouter,
        )}
        onClick={(event) => {
          if (!isPrimaryActivation(event)) return;
          event.preventDefault();
          onReference(target.record_key, event.currentTarget, target);
        }}
      >
        {label.text}
      </Button>
    </AtlasTooltip>
  );
}
