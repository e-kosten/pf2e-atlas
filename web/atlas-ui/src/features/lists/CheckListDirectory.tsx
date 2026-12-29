import { useRouter } from "@tanstack/react-router";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { AtlasApiError, getSavedListItemNote } from "../../api/atlasApi";
import { Button, Typography } from "antd";
import { requireFreshRead } from "../../shared/queries/savedQueries";
import {
  invalidateSavedListQueries,
  savedListsKey,
  useSavedLists,
} from "./savedListQueries";
import { listDestination } from "../../app/destinations";
import { destinationHref } from "../../app/navigation";

export function CheckListDirectory({
  onChecked,
  attachment,
}: {
  onChecked: () => void;
  attachment?: { name: string; recordKey: string; listKey?: string };
}) {
  const atlasRouter = useRouter();
  const client = useQueryClient();
  const lists = useSavedLists({ enabled: false, includeArchived: true });
  const check = useMutation({
    retry: false,
    mutationFn: async () => {
      // Tag suggestions may still be loading a pre-create directory.
      void client.cancelQueries({ queryKey: ["saved-lists"] });
      void client.invalidateQueries({ queryKey: ["saved-lists"], exact: true });
      const { lists: directory } = await requireFreshRead(
        client,
        savedListsKey(true),
        async () => (await lists.refetch({ throwOnError: true })).data!,
      );
      // Only inspect an exact candidate. A name match cannot prove this
      // attempt created it, so never retry or select it automatically.
      const list =
        attachment &&
        directory.find((item) =>
          attachment.listKey
            ? item.list_key === attachment.listKey
            : item.name === attachment.name,
        );
      if (!attachment || !list) return { directory };
      let present;
      try {
        const item = await getSavedListItemNote(list.list_key, attachment.recordKey);
        if (item.list_key !== list.list_key || item.record_key !== attachment.recordKey)
          throw new Error("The list changed.");
        present = true;
      } catch (error) {
        if (!(
          error instanceof AtlasApiError &&
          error.appError?.code === "saved_list_item_not_found"
        ))
          throw error;
        present = false;
      }
      // A confirmed attachment can also be visible in an open sibling tab.
      if (present) await invalidateSavedListQueries(client, [list.list_key, list.slug]);
      return { directory, membership: { key: list.list_key, present } };
    },
  });
  return (
    <div>
      <Button
        size="small"
        loading={check.isPending}
        onClick={() => check.mutate(undefined, { onSuccess: onChecked })}
      >
        Check list directory
      </Button>
      {lists.isError && <p role="status">The list directory could not load.</p>}
      {check.isError && !lists.isError && (
        <p role="status">
          Couldn’t check whether the record is in the list. Try again.
        </p>
      )}
      {check.data && (
        <div
          aria-label="List directory"
          role="region"
          className="list-create-directory"
        >
          {check.data.directory.length ? (
            <ul>
              {check.data.directory.map((list) => (
                <li key={list.list_key}>
                  <Typography.Link
                    href={destinationHref(
                      listDestination({ slug: list.slug, selectedRecordKey: null }),
                      atlasRouter,
                    )}
                    target="_blank"
                    rel="noopener"
                  >
                    {list.name} ({list.slug})
                  </Typography.Link>
                  {check.data?.membership?.key === list.list_key && (
                    <span role="status">
                      {check.data.membership.present
                        ? " — Record already in this list"
                        : " — Record not in this list"}
                    </span>
                  )}
                </li>
              ))}
            </ul>
          ) : (
            <p>No saved lists.</p>
          )}
        </div>
      )}
    </div>
  );
}
