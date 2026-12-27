import { Popover } from "antd";
import { useRef, useState, type ReactElement, type ReactNode } from "react";

/** Path-dependent actions share a chooser. The workspace can also open it
 * from a command (List, Copy) outside the anchor itself. */
export function GraphPathChooser({
  children,
  content,
  opener,
  open,
  onDismiss,
}: {
  children: ReactElement;
  content: ReactNode;
  opener?: string;
  open?: boolean;
  onDismiss?: () => void;
}) {
  const [visible, setVisible] = useState(false);
  const choices = useRef<HTMLElement>(null);
  const origin = useRef<HTMLElement | null>(null);
  function dismiss(restore: boolean) {
    if (open !== undefined) onDismiss?.();
    else {
      setVisible(false);
      if (restore) origin.current?.focus({ preventScroll: true });
    }
  }
  return (
    <Popover
      destroyOnHidden
      trigger="click"
      placement="bottomRight"
      title="Choose a path"
      open={open ?? visible}
      onOpenChange={(next) => {
        if (!next) dismiss(false);
        else if (open === undefined) {
          origin.current =
            document.activeElement instanceof HTMLElement
              ? document.activeElement
              : null;
          setVisible(true);
        }
      }}
      afterOpenChange={(next) => {
        const dialog = choices.current;
        if (next && dialog)
          (dialog.querySelector<HTMLElement>("a[href], button") ?? dialog).focus({
            preventScroll: true,
          });
      }}
      content={
        <section
          ref={choices}
          role="dialog"
          data-progression-path-choice={opener}
          tabIndex={-1}
          aria-label="Choose a path"
          className="progression-page__path-choices"
          onKeyDownCapture={(event) => {
            if (event.key === "Escape") {
              event.stopPropagation();
              dismiss(true);
            }
          }}
        >
          {content}
        </section>
      }
    >
      {children}
    </Popover>
  );
}
