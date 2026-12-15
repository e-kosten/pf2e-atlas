import { Input, Tabs } from "antd";
import { Search } from "lucide-react";
import { useState, type RefObject } from "react";
import type { DirectoryInput, DirectoryKind } from "../../app/routeSearch";
import { PrimaryToolbar } from "../../shared/ui/PrimaryToolbar";
import { ChoicePicker } from "../../shared/ui/pickers/ChoicePicker";
import { literalInputProps } from "../../shared/ui/forms/literalInputProps";

type State = Required<DirectoryInput>;
const views = [
  { key: "active", label: "Active" },
  { key: "archived", label: "Archived" },
  { key: "all", label: "All" },
] as const;

export function DirectoryToolbar({
  kind,
  state,
  tags,
  change,
  tabs,
}: {
  kind: DirectoryKind;
  state: State;
  tags: string[];
  change: (next: State) => void;
  tabs: RefObject<HTMLDivElement | null>;
}) {
  const [name, setName] = useState(state.query);
  const [previous, setPrevious] = useState(state.query);
  if (previous !== state.query) {
    setPrevious(state.query);
    if (name.trim() !== state.query) setName(state.query);
  }
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const selected = [...state.include, ...state.exclude];
  return (
    <>
      <div ref={tabs}>
        <Tabs
          aria-label={kind === "lists" ? "List views" : "Encounter views"}
          activeKey={state.view}
          items={[...views]}
          onChange={(value) => change({ ...state, view: value as State["view"] })}
        />
      </div>
      <PrimaryToolbar className="directory-filters">
        <Input
          {...literalInputProps}
          className="directory-filters__search"
          aria-label={kind === "lists" ? "Search saved lists" : "Search encounters"}
          placeholder={"Search " + kind + "…"}
          prefix={<Search size={16} />}
          allowClear
          value={name}
          onChange={(event) => {
            setName(event.target.value);
            change({ ...state, query: event.target.value });
          }}
        />
        <ChoicePicker
          disabled={!tags.length && !selected.length}
          id={kind + "-tags"}
          label="Tags"
          choices={tags.map((tag) => ({ value: tag, label: tag }))}
          selected={selected}
          stateOf={(tag) =>
            state.include.includes(tag)
              ? "include"
              : state.exclude.includes(tag)
                ? "exclude"
                : "neutral"
          }
          onChange={(tag, next) => {
            const include = state.include.filter((value) => value !== tag);
            const exclude = state.exclude.filter((value) => value !== tag);
            if (next === "include") include.push(tag);
            if (next === "exclude") exclude.push(tag);
            change({ ...state, include, exclude });
          }}
          open={open}
          onOpenChange={(value) => {
            setOpen(value);
            if (!value) setText("");
          }}
          text={text}
          onTextChange={setText}
        />
      </PrimaryToolbar>
    </>
  );
}
