import { useContextualReader } from "./recordExploreLocation";
import { AtlasTooltip } from "../ui/AtlasTooltip";
import { isPrimaryActivation } from "../../app/navigation";
import { Button } from "antd";
import { ArrowLeft, ExternalLink, X } from "lucide-react";
import type { RecordPreviewContentProps } from "./recordPreviewTypes";
export function RecordPreviewActions({
  actions,
  secondaryActions,
  contextActions,
  onClose,
  onOpenFullPage,
  fullPageHref,
  readingHistory,
  fullPageDisabled = false,
}: {
  actions?: React.ReactNode;
  secondaryActions?: React.ReactNode;
  contextActions?: React.ReactNode;
  onClose: () => void;
  onOpenFullPage: () => void;
  fullPageHref?: string;
  fullPageDisabled?: boolean;
  readingHistory?: RecordPreviewContentProps["readingHistory"];
}) {
  const contextual = useContextualReader();
  return (
    <div className="record-preview-toolbar">
      {contextActions}
      <div className="action-group record-preview-toolbar__navigation">
        {readingHistory?.canGoBack && (
          <Button
            size="middle"
            icon={<ArrowLeft size={14} />}
            onClick={readingHistory.onBack}
          >
            Back
          </Button>
        )}
        {actions}
        {secondaryActions}
        <AtlasTooltip title="Open full page">
          <Button
            aria-label="Open reference full page"
            icon={<ExternalLink size={16} aria-hidden="true" />}
            href={fullPageHref}
            target={contextual ? "_blank" : undefined}
            rel={contextual ? "noopener" : undefined}
            disabled={fullPageDisabled}
            onClick={(event) => {
              if (fullPageHref && !isPrimaryActivation(event)) return;
              event.preventDefault();
              onOpenFullPage();
            }}
            size="middle"
          />
        </AtlasTooltip>
        <AtlasTooltip title="Close reference">
          <Button
            aria-label="Close reference preview"
            icon={<X size={16} aria-hidden="true" />}
            onClick={onClose}
            size="middle"
          />
        </AtlasTooltip>
      </div>
    </div>
  );
}
