import type { ReactNode } from "react";

export function DocumentPagePane({
  identity,
  children,
  layout = "document",
  pending = false,
}: {
  identity?: ReactNode;
  children: ReactNode;
  layout?: "document" | "creature";
  pending?: boolean;
}) {
  return (
    <section
      className={
        pending
          ? "record-view__pending"
          : `record-view__pane record-view__pane--${layout}`
      }
    >
      {identity}
      {children}
    </section>
  );
}
