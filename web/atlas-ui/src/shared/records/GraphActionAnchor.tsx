import { useImperativeHandle, type Ref, type RefObject } from "react";

// As in AtlasTooltip, give Ant the existing DOM anchor. A large stack can
// keep all its buttons mounted without a live popup per control. Use a ref
// when the button itself can be replaced during a graph edit.
export function GraphActionAnchor({
  anchor,
  ref,
}: {
  anchor: HTMLElement | RefObject<HTMLElement | null>;
  ref?: Ref<HTMLElement>;
}) {
  useImperativeHandle(
    ref,
    () => (anchor instanceof HTMLElement ? anchor : anchor.current!),
    [anchor],
  );
  return null;
}
