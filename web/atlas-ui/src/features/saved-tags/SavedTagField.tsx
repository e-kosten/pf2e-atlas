import { useQuery } from "@tanstack/react-query";
import { Button, Form, Select } from "antd";
import { useMemo } from "react";
import { getEncounters } from "../../api/atlasApi";
import { ErrorNotice } from "../../shared/feedback/ErrorNotice";
import { isSharedFailure } from "../../shared/feedback/errorMessages";
import { normalizeTags, savedTagOptions } from "../../shared/savedTags";
import { searchableSelectProps } from "../../shared/ui/pickers/searchableSelectProps";
import { useSavedLists } from "../lists/savedListQueries";

function useTagSuggestions(enabled: boolean) {
  const lists = useSavedLists({ enabled, includeArchived: true });
  const encounters = useQuery({
    queryKey: ["encounters"],
    queryFn: getEncounters,
    enabled,
  });
  const options = useMemo(
    () =>
      savedTagOptions([
        ...(lists.data?.lists ?? []),
        ...(encounters.data?.encounters ?? []),
      ]).map((tag) => ({ label: tag, value: tag })),
    [lists.data, encounters.data],
  );
  const failed = [lists, encounters].filter(
    (query) => query.error && !isSharedFailure(query.error),
  );
  return {
    options,
    error: failed[0]?.error,
    retrying: failed.some((query) => query.isFetching),
    retry: () => {
      for (const query of failed) void query.refetch();
    },
  };
}

export function SavedTagField({ open }: { open: boolean }) {
  const suggestions = useTagSuggestions(open);
  return (
    <Form.Item
      name="tags"
      label="Tags"
      normalize={normalizeTags}
      extra={
        suggestions.error && (
          <ErrorNotice
            compact
            error={suggestions.error}
            title="Tag suggestions could not load."
            description="You can still enter tags."
            action={
              <Button
                size="small"
                loading={suggestions.retrying}
                onClick={suggestions.retry}
              >
                Retry
              </Button>
            }
          />
        )
      }
    >
      <Select
        {...searchableSelectProps}
        mode="tags"
        showSearch={{ optionFilterProp: "label" }}
        options={suggestions.options}
        tokenSeparators={[","]}
      />
    </Form.Item>
  );
}
