import {
  useContext,
  useMemo,
  useLayoutEffect,
  useRef,
  useState,
  type RefObject,
} from "react";
import type { useProgressionGraph } from "./progressionGraphSession";
import type { ListTarget } from "./ProgressionListLayout";
import type { PreviewTicket } from "./ProgressionQuickPreview";
import { ReferenceDrawerVisible } from "./ReferenceHelp";
import type { GraphQuickRead } from "./PreparedContent";

type Graph = ReturnType<typeof useProgressionGraph>;

type PickerDraft = {
  filter: string;
  leadsOnly: boolean;
  expanded: ReadonlySet<string>;
  checked?: ReadonlySet<string>;
  showingChecked?: boolean;
  target?: ListTarget;
  rule?: { key: string; token: symbol };
};

export type PickerRequest = PickerDraft & {
  id: string;
  ticket: symbol;
  reader?: {
    key: string;
    token: symbol;
    state: "pending" | "presented" | "return";
    cancel?: () => void;
    book?: PreviewTicket;
  };
  visit: Graph["visitKey"];
  version: symbol;
  commit?: { version: symbol; feedback: string; filter: string };
  placementRef: RefObject<{ host: HTMLElement; x: number; y: number } | undefined>;
  positionRef: RefObject<{ top: number; focus?: string }>;
};

// A graph visit can move between the embedded and fullscreen canvases. The
// portal owns the trigger and focus, but the visit owns this one live request.
export function useQuickPicker(graph: Graph) {
  const { frame, bookmark, setDemand, staleError } = graph;
  const visit = graph.visitKey;
  const covered = useContext(ReferenceDrawerVisible);
  const [request, setRequest] = useState<PickerRequest>();
  // Only the submitter may carry an open picker over a change of model.
  // The query cache can publish the new frame after the local state update.
  if (
    request?.commit &&
    request.version !== request.commit.version &&
    request.commit.version === frame?.version
  ) {
    setRequest({
      ...request,
      version: request.commit.version,
      checked: undefined,
      showingChecked: false,
      target: undefined,
    });
  }
  const active =
    request &&
    frame &&
    !staleError &&
    request.visit === visit &&
    (request.version === frame.version || request.commit?.version === frame.version) &&
    (frame.canvas.items.has(request.id) ||
      (request.id === graph.selected && graph.preview))
      ? request
      : undefined;
  if (request && !active) setRequest(undefined);
  const id = active?.id;
  const book = active?.reader?.state !== "return" ? active?.reader?.book : undefined;
  const preview = active?.rule ?? book;
  const ids = useMemo(() => (id ? [id] : []), [id]);
  useLayoutEffect(() => {
    if (!ids.length) return;
    setDemand({ ids, preview });
    return () => setDemand(undefined);
  }, [ids, preview, setDemand]);
  const facts = graph.quickPreview;
  useLayoutEffect(() => {
    if (book && facts?.token === book.token) book.publish(facts.facts);
  }, [book, facts]);
  useLayoutEffect(() => () => book?.publish(undefined), [book]);

  // Ant normally dismisses on mousedown. A fullscreen handoff is the one
  // outside press that transfers the same picker to a replacement trigger.
  const transferring = useRef(false);
  useLayoutEffect(() => {
    if (!id) return;
    function track(event: PointerEvent) {
      transferring.current =
        event.target instanceof Element &&
        !!event.target.closest(
          "[data-graph-fullscreen], .progression-graph-modal .ant-modal-close",
        );
    }
    window.addEventListener("pointerdown", track, true);
    return () => window.removeEventListener("pointerdown", track, true);
  }, [id]);

  // The list is interactive while the drawer waits for its first record.
  // A new picker action owns focus and supersedes that opening, even if
  // the resulting edit has not published its new graph version yet.
  function cancelPendingRead() {
    const reader = active?.reader;
    if (reader?.state !== "pending") return;
    setRequest((old) =>
      old?.reader?.token === reader.token ? { ...old, reader: undefined } : old,
    );
    reader.cancel?.();
  }

  function show(id: string, target?: ListTarget) {
    if (!frame || staleError) return;
    cancelPendingRead();
    const saved = !target && bookmark?.quick?.id === id ? bookmark.quick : undefined;
    transferring.current = false;
    setRequest({
      id,
      ticket: Symbol(),
      visit,
      version: frame.version,
      target,
      filter: saved?.filter ?? "",
      leadsOnly: saved?.leadsOnly ?? false,
      expanded: new Set(saved?.expanded),
      placementRef: { current: undefined },
      positionRef: { current: { top: saved?.top ?? 0 } },
    });
  }
  // A delayed first read may be replaced before its drawer appears. Only
  // its own request can suspend or return focus to this live picker.
  function read(key: string, book?: PreviewTicket): GraphQuickRead["update"] {
    const token = Symbol();
    return (state, cancel) => {
      setRequest((old) => {
        if (
          !old ||
          old.ticket !== active?.ticket ||
          old.version !== active.version ||
          old.visit !== active.visit
        )
          return old;
        if (state !== "pending" && old.reader?.token !== token) return old;
        if (state === "navigate") return undefined;
        if (old.reader?.state === state && old.reader.token === token) return old;
        return { ...old, reader: { key, token, state, cancel, book } };
      });
    };
  }
  return {
    read,
    show,
    request: active,
    covered,
    added: (version: symbol, feedback: string) => {
      if (!active) return;
      setRequest((old) =>
        old?.ticket === active.ticket
          ? { ...old, commit: { version, feedback, filter: active.filter } }
          : old,
      );
    },
    active: !!active,
    cancelPendingRead,
    close: () => {
      cancelPendingRead();
      setRequest(undefined);
    },
    change: (draft: Partial<PickerDraft>) => {
      cancelPendingRead();
      setRequest((old) =>
        old && old.ticket === active?.ticket
          ? {
              ...old,
              ...draft,
              commit:
                (draft.filter !== undefined || draft.leadsOnly !== undefined) &&
                old.commit?.version === old.version
                  ? undefined
                  : old.commit,
            }
          : old,
      );
    },
    dismiss: (outside = false) => {
      if (
        outside &&
        (transferring.current || covered || active?.reader?.state === "presented")
      )
        return;
      active?.reader?.cancel?.();
      setRequest((old) => (old?.ticket === active?.ticket ? undefined : old));
    },
  };
}
