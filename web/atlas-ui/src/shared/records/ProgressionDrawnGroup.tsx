import { SeparateBranches, QuickAdd } from "./ProgressionGraphEdits";
import { Popover } from "antd";
import { ChevronDown, Layers3 } from "lucide-react";
import { useEffectEvent, useLayoutEffect, useRef, type ReactNode } from "react";
import type { DrawnGroup, DrawnMember } from "./progressionGraphDisplay";
import type { GraphBookmark } from "./progressionGraphSession";

export type MemberPanelProps = {
  memberList?: GraphBookmark["memberList"];
  onListChange: (list: GraphBookmark["memberList"], ifOpen?: string) => void;
  onMembersVisible: (ids: string[]) => void;
};

export function ProgressionDrawnGroup({
  id,
  group,
  selected,
  highlight,
  connectionFocus,
  memberList,
  onListChange,
  onMembersVisible,
  onFocus,
  renderMember,
}: MemberPanelProps & {
  id: string;
  group: DrawnGroup;
  selected: string;
  highlight?: Set<string>;
  connectionFocus: boolean;
  onFocus: () => void;
  renderMember: (entry: DrawnMember) => ReactNode;
}) {
  const trigger = useRef<HTMLButtonElement>(null);
  const open = memberList?.id === id;
  const current = group.members.find((m) => m.relation.target === selected);
  const lit = group.members.filter((m) => highlight?.has(m.relation.target));
  const folded = group.members.filter((m) => !m.connected);
  const highlighted = lit.filter((m) => !m.connected);
  const sample =
    current && !current.connected
      ? [current]
      : highlighted.length
        ? highlighted
        : folded;
  const description = !sample.length
    ? "All members shown below"
    : sample
        .slice(0, 2)
        .map((entry) => entry.item.label)
        .join(", ") + (sample.length > 2 ? "…" : "");
  const title = group.label + " · " + group.members.length + " grouped";
  return (
    <div
      className="progression-graph__node progression-graph__compound"
      data-kind="group"
      data-selected={current ? "" : undefined}
      data-connector-endpoint={lit.length ? "" : undefined}
      data-connection-focus={connectionFocus ? "" : undefined}
    >
      <div className="progression-graph__group-row">
        <Popover
          placement="bottom"
          trigger="click"
          open={open}
          destroyOnHidden
          arrow={false}
          getPopupContainer={(button) =>
            button.closest<HTMLElement>(".progression-graph__body") ?? document.body
          }
          onOpenChange={(show) =>
            onListChange(show ? { id, member: current?.relation.target } : null)
          }
          content={
            <MemberList
              title={title}
              group={group}
              memberList={memberList}
              onMembersVisible={onMembersVisible}
              onListChange={onListChange}
              renderMember={renderMember}
              close={() => {
                onListChange(null);
                trigger.current?.focus({ preventScroll: true });
              }}
            />
          }
        >
          <button
            type="button"
            ref={trigger}
            className="progression-graph__stack"
            data-kind="group"
            data-graph-node={id}
            data-selected={current ? "" : undefined}
            data-connector-endpoint={lit.length ? "" : undefined}
            data-connection-focus={connectionFocus ? "" : undefined}
            aria-expanded={open}
            aria-label={title}
            aria-haspopup="dialog"
            onFocus={onFocus}
          >
            <span className="progression-graph__stack-title">
              <Layers3 size={15} aria-hidden />
              {group.label}
              <ChevronDown size={14} aria-hidden />
            </span>
            <span className="progression-graph__stack-example">{description}</span>
            <span className="progression-graph__stack-count">
              {group.members.length} grouped
            </span>
          </button>
        </Popover>
        <QuickAdd id={id} label={group.label} group={group} />
      </div>
      {group.members
        .filter((m) => m.connected)
        .map((member) => (
          <div
            className="progression-graph__connected"
            key={member.relation.id}
            data-member={member.relation.target}
          >
            {renderMember(member)}
          </div>
        ))}
    </div>
  );
}

function MemberList({
  group,
  memberList,
  renderMember,
  onMembersVisible,
  onListChange,
  close,
  title,
}: MemberPanelProps & {
  group: DrawnGroup;
  title: string;
  renderMember: (entry: DrawnMember) => ReactNode;
  close: () => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  const notify = useEffectEvent(onMembersVisible);
  const restore = useEffectEvent((el: HTMLUListElement) => {
    el.scrollTop = memberList?.top ?? 0;
    const buttons = [...el.querySelectorAll<HTMLButtonElement>("[data-graph-node]")];
    const saved = buttons.find((b) => b.dataset.graphNode === memberList?.member);
    const button = saved ?? buttons[0];
    button?.focus({ preventScroll: true });
    if (saved && !memberList?.top) el.scrollTop = saved.offsetTop - el.offsetTop;
  });
  useLayoutEffect(() => {
    const el = list.current!;
    restore(el);
    const active = new Set<string>();
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          const id = (entry.target as HTMLElement).dataset.member!;
          if (entry.isIntersecting) active.add(id);
          else active.delete(id);
        }
        notify([...active]);
      },
      { root: el },
    );
    for (const row of el.children) observer.observe(row);
    return () => {
      observer.disconnect();
      notify([]);
    };
  }, [group]);
  return (
    <div
      role="dialog"
      aria-label={title}
      className="progression-graph__members"
      onKeyDownCapture={(event) => {
        // A member's quick-add is portaled outside this dialog. Let it
        // handle Escape first and return focus to the member's add button.
        if (
          event.key === "Escape" &&
          event.currentTarget.contains(event.target as Node)
        ) {
          event.stopPropagation();
          event.preventDefault();
          close();
        }
      }}
    >
      <strong>{title}</strong>
      <ul
        ref={list}
        onFocus={(event) => {
          const member =
            event.target.closest<HTMLElement>("[data-member]")?.dataset.member;
          if (memberList && member !== memberList.member)
            onListChange(
              { ...memberList, member, top: event.currentTarget.scrollTop },
              memberList.id,
            );
        }}
        onScroll={(event) => {
          if (memberList)
            onListChange(
              { ...memberList, top: event.currentTarget.scrollTop },
              memberList.id,
            );
        }}
      >
        {group.members.map((entry) => (
          <li key={entry.relation.id} data-member={entry.relation.target}>
            {renderMember(entry)}
          </li>
        ))}
      </ul>
      <SeparateBranches group={group} close={close} />
    </div>
  );
}
