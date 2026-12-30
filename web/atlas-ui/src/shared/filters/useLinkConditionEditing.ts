import {
  createContext,
  useContext,
  useLayoutEffect,
  useRef,
  useState,
  type RefObject,
} from "react";
import type { QueryRelationship } from "../../generated/atlas";
import { restoreOverlayFocus } from "../ui/overlays/restoreOverlayFocus";
import { chipLinkClauses, type FilterPanelState } from "./filterControls";
import { sameRelationship, type LinkLeaf } from "./linkPredicates";
import { LinkPickerContext, type LinkPickerProps } from "./LinkPickerContext";
import type { PredicateRule } from "./queryBuilder";
import type { useFilterEditor } from "./useFilterEditor";

export const LinkEditingContext = createContext<{
  open: (
    rule: PredicateRule,
    replace: (next: PredicateRule) => void,
    opener?: HTMLElement,
  ) => void;
  title: (leaf: LinkLeaf) => string;
} | null>(null);

/** Keep the opening context for the picker, but validate and apply against the live editor. */
export function useLinkConditionEditing(
  workspace: FilterPanelState,
  prepared: ReturnType<typeof useFilterEditor>,
  advancedTrigger: RefObject<HTMLButtonElement | null>,
) {
  const { search, filterEditor: editor } = workspace;
  const linksTrigger = useRef<HTMLButtonElement>(null);
  const Picker = useContext(LinkPickerContext);
  const [picker, setPicker] = useState<{
    key: string;
    advanced: boolean;
    props: LinkPickerProps;
  } | null>(null);
  const [draftLabels, setDraftLabels] = useState<
    Record<
      string,
      { relationship: QueryRelationship; title: string; generation: string }
    >
  >({});
  const generation =
    workspace.filterDiscoveryContext?.expected_artifact_generation ??
    editor?.artifact_generation;
  const latestContext = useRef({ generation, filter: search.filter, prepared });
  useLayoutEffect(() => {
    latestContext.current = { generation, filter: search.filter, prepared };
  }, [generation, search.filter, prepared]);
  function linkTitle(leaf: LinkLeaf): string {
    const draft = draftLabels[leaf.clause_id ?? ""];
    const presentation = editor?.relationship_clauses.find(
      (entry) =>
        entry.clause_id === leaf.clause_id &&
        sameRelationship(entry.relationship, leaf.relationship),
    );
    if (
      presentation &&
      (!workspace.filterDiscoveryContext?.expected_artifact_generation ||
        editor?.artifact_generation ===
          workspace.filterDiscoveryContext.expected_artifact_generation)
    )
      return presentation.status === "available"
        ? presentation.title +
            (leaf.relationship.selection.embedded_path.length
              ? ` · ${presentation.record?.title ?? presentation.title}`
              : "")
        : "Record unavailable";
    if (
      draft &&
      generation === draft.generation &&
      sameRelationship(draft.relationship, leaf.relationship)
    )
      return draft.title;
    return workspace.filterDiscoveryError
      ? "Couldn’t load record name"
      : "Loading record…";
  }
  function openPicker(
    initial: QueryRelationship | undefined,
    id: string,
    confirm: (relationship: QueryRelationship, excluded: boolean) => string | null,
    {
      opener,
      advanced = false,
      initialExcluded = false,
    }: {
      opener?: HTMLElement;
      advanced?: boolean;
      initialExcluded?: boolean;
    } = {},
  ) {
    if (!Picker) throw new Error("Link condition picker provider is required");
    const openingQuery = prepared.query;
    let restoreToolbarFocus = false;
    const parentContext = prepared.linkDiscoveryContext(id, advanced);
    const key = crypto.randomUUID();
    const close = () =>
      setPicker((current) =>
        current?.key === key
          ? { ...current, props: { ...current.props, open: false } }
          : current,
      );
    setPicker({
      key,
      advanced,
      props: {
        open: true,
        initial,
        initialExcluded,
        parent: {
          ...parentContext,
          filter: workspace.fixedFilter
            ? {
                kind: "all_of",
                children: [
                  workspace.fixedFilter,
                  ...[parentContext.filter].flatMap((filter) =>
                    filter ? [filter] : [],
                  ),
                ],
              }
            : parentContext.filter,
          expected_artifact_generation: generation ?? null,
          list_ref:
            workspace.filterDiscoveryContext?.kind === "saved_list"
              ? workspace.filterDiscoveryContext.list_ref
              : null,
          spell_offer:
            workspace.resultRequest?.spell_offer ??
            workspace.filterDiscoveryContext?.spell_offer,
          connection_scope: workspace.resultRequest?.connection_scope ?? null,
        },
        afterClose: () => {
          const target = restoreToolbarFocus
            ? (linksTrigger.current ?? advancedTrigger.current)
            : opener;
          if (target?.isConnected) target.focus({ preventScroll: true });
        },
        onCancel: close,
        onConfirm: (relationship, selection, excluded) => {
          const currentGeneration = latestContext.current.generation;
          if (
            selection &&
            currentGeneration &&
            selection.artifact_generation !== currentGeneration
          )
            return "The reference collection changed. Refresh results before changing this condition.";
          if (
            advanced &&
            JSON.stringify(latestContext.current.prepared.query) !==
              JSON.stringify(openingQuery)
          )
            return "Filters changed. Reopen this condition before applying changes.";
          if (
            !advanced &&
            initial &&
            !chipLinkClauses(latestContext.current.filter).some(
              (leaf) =>
                leaf.clause_id === id && sameRelationship(leaf.relationship, initial),
            )
          )
            return "This condition changed. Reopen it before applying changes.";
          const error = confirm(relationship, excluded);
          if (error) return error;
          restoreToolbarFocus = !advanced && !!initial && excluded;
          if (selection)
            setDraftLabels((current) => ({
              ...current,
              [id]: {
                relationship,
                title: selection.record.title,
                generation: selection.artifact_generation,
              },
            }));
          close();
          return null;
        },
      },
    });
  }
  const linkEditing = {
    title: linkTitle,
    open: (
      rule: PredicateRule,
      replace: (next: PredicateRule) => void,
      opener?: HTMLElement,
    ) => {
      const initial = rule.value?.selection
        ? ({ ...rule.value, direction: rule.operator } as QueryRelationship)
        : undefined;
      const id = rule.id ?? crypto.randomUUID();
      openPicker(
        initial,
        id,
        (relationship, excluded) => {
          replace({
            ...rule,
            id,
            operator: relationship.direction,
            value: relationship,
            meta: { ...rule.meta, atlasExcluded: excluded },
          });
          return null;
        },
        {
          advanced: true,
          initialExcluded: !!rule.meta?.atlasExcluded,
          opener,
        },
      );
    },
  };

  function add() {
    const id = crypto.randomUUID();
    openPicker(
      undefined,
      id,
      (relationship, excluded) =>
        latestContext.current.prepared.addLink(relationship, id, excluded),
      { opener: linksTrigger.current ?? undefined },
    );
  }
  function edit(leaf: LinkLeaf, opener: HTMLElement) {
    openPicker(
      leaf.relationship,
      leaf.clause_id!,
      (next, excluded) => latestContext.current.prepared.editLink(leaf, next, excluded),
      { opener },
    );
  }
  function remove(leaf: LinkLeaf) {
    const trigger = linksTrigger.current ?? advancedTrigger.current;
    restoreOverlayFocus(
      trigger,
      trigger?.ownerDocument.activeElement as HTMLElement | null,
    );
    latestContext.current.prepared.editLink(leaf, null);
  }
  return {
    picker: Picker ? picker : null,
    editing: linkEditing,
    trigger: linksTrigger,
    add,
    edit,
    remove,
  };
}
