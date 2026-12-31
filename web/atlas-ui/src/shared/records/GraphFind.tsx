import { Input, type InputRef } from "antd";
import { ArrowDown, ArrowUp, X, CornerDownLeft } from "lucide-react";
import { useEffectEvent, useLayoutEffect, useRef, useState } from "react";
import { PaneIconButton } from "../ui/actions/PaneAction";
import { literalInputProps } from "../ui/forms/literalInputProps";
import type { navigationCards } from "./progressionGraphNavigation";
import type { ProgressionNode } from "./progressionGraphLayout";

export function GraphFind({
  cards,
  shown,
  preview,
  choose,
  close,
}: {
  shown?: ReturnType<typeof navigationCards>;
  cards: ReturnType<typeof navigationCards>;
  preview: (node: ProgressionNode | undefined, height: number) => void;
  choose: (id: string) => void;
  close: () => void;
}) {
  const field = useRef<InputRef>(null);
  const panel = useRef<HTMLDivElement>(null);
  const [text, setText] = useState("");
  const [index, setIndex] = useState(0);
  const query = text.trim().toLocaleLowerCase();
  const matches = query
    ? cards.filter((c) => c.label?.toLocaleLowerCase().includes(query))
    : [];
  const match = matches[index];
  const displayed = shown ? shown.find((c) => c.id === match?.id) : match;
  const next = (step: number) => {
    if (matches.length) setIndex((index + step + matches.length) % matches.length);
  };
  useLayoutEffect(() => {
    field.current?.focus({ preventScroll: true });
  }, []);
  const show = useEffectEvent(preview);
  useLayoutEffect(() => {
    const el = panel.current!;
    const update = () => show(displayed?.node, el.offsetHeight + 12);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  }, [match, displayed]);
  return (
    <div
      ref={panel}
      role="search"
      aria-label="Find in graph"
      className="graph-find"
      onKeyDownCapture={(e) => {
        if (e.nativeEvent.isComposing) return;
        if (e.key === "Escape") {
          e.stopPropagation();
          e.preventDefault();
          close();
        }
        if (!(e.target instanceof HTMLInputElement)) return;
        if (e.key === "Enter" && match) {
          e.preventDefault();
          choose(match.id);
        }
        if (e.key === "ArrowUp" || e.key === "ArrowDown") {
          e.preventDefault();
          next(e.key === "ArrowUp" ? -1 : 1);
        }
      }}
    >
      <div className="graph-find__row">
        <Input
          {...literalInputProps}
          ref={field}
          aria-label="Find drawn cards"
          placeholder="Find in graph"
          allowClear
          value={text}
          onChange={(e) => {
            setText(e.target.value);
            setIndex(0);
          }}
        />
        <PaneIconButton
          label="Previous match"
          icon={<ArrowUp size={16} />}
          disabled={matches.length < 2}
          onClick={() => next(-1)}
        />
        <PaneIconButton
          label="Next match"
          icon={<ArrowDown size={16} />}
          disabled={matches.length < 2}
          onClick={() => next(1)}
        />
        <PaneIconButton label="Close find" icon={<X size={16} />} onClick={close} />
      </div>
      <div aria-live="polite">
        {match ? (
          <button
            type="button"
            className="graph-find__match"
            onClick={() => choose(match.id)}
          >
            <span>
              {match.label}
              {!displayed && " · Outside this branch"}
            </span>
            <span>
              {index + 1} of {matches.length}
            </span>
            <CornerDownLeft size={14} aria-hidden />
          </button>
        ) : (
          query && (
            <div className="graph-find__empty">No matching cards on this graph</div>
          )
        )}
      </div>
    </div>
  );
}
