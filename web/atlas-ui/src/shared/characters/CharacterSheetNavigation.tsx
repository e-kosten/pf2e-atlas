import { Select } from "antd";
import { useLayoutEffect, useRef, useState, type ReactNode } from "react";

export function CharacterSheetNavigation({
  tabs,
  find,
  sections,
  selected,
  onSelect,
}: {
  tabs: ReactNode;
  find: (compact: boolean) => ReactNode;
  sections: { key: string; label: string }[];
  selected: string;
  onSelect: (key: string) => void;
}) {
  const [compact, setCompact] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const moveFocus = useRef(false);
  useLayoutEffect(() => {
    const toolbar = root.current;
    const sheet = toolbar?.closest(".character-sheet");
    if (!toolbar || !sheet || typeof ResizeObserver === "undefined") return;
    const update = (width: number) => {
      if (!width) return;
      const next = width < 720;
      if (next === compact) return;
      const focused = toolbar.ownerDocument.activeElement;
      moveFocus.current =
        !!focused?.closest(
          compact ? ".character-sheet__section-picker" : ".ant-tabs-nav",
        ) && sheet.contains(focused);
      setCompact(next);
    };
    update(sheet.getBoundingClientRect().width);
    const observer = new ResizeObserver(([entry]) => update(entry.contentRect.width));
    observer.observe(sheet);
    return () => observer.disconnect();
  }, [compact]);

  useLayoutEffect(() => {
    if (!moveFocus.current) return;
    moveFocus.current = false;
    root.current
      ?.closest(".character-sheet")
      ?.querySelector<HTMLElement>(
        compact
          ? ".character-sheet__section-picker input"
          : '[role="tab"][aria-selected="true"]',
      )
      ?.focus({ preventScroll: true });
  }, [compact]);

  return (
    <>
      <div
        ref={root}
        className={
          compact
            ? "character-sheet__navigation character-sheet__navigation--compact"
            : "character-sheet__navigation"
        }
      >
        {find(compact)}
        {compact && (
          <Select
            aria-label="Character sheet section"
            className="character-sheet__section-picker"
            options={sections.map(({ key, label }) => ({ value: key, label }))}
            value={selected}
            onChange={onSelect}
            popupMatchSelectWidth={false}
            virtual={false}
          />
        )}
      </div>
      {tabs}
    </>
  );
}
