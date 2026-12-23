import { LoadingStatus } from "../ui/LoadingStatus";
import { Flex, Pagination } from "antd";
import { cloneElement, isValidElement, type AriaAttributes } from "react";
import type { SearchPageView } from "../../generated/atlas";

export function EvidencePagination({
  page,
  label,
  loading,
  disabled,
  onChange,
}: {
  page: SearchPageView;
  label: string;
  loading: boolean;
  disabled?: boolean;
  onChange: (number: number) => void;
}) {
  return (
    <Flex align="center" gap="small">
      {/* Ant's simple input retains the requested number even when current
          hasn't changed. Reset the disabled control to the visible page. */}
      <Pagination
        key={loading || disabled ? "pending" : "active"}
        size="small"
        simple
        current={page.number}
        pageSize={page.size}
        total={page.total}
        showSizeChanger={false}
        itemRender={(_number, type, element) =>
          (type === "prev" || type === "next") &&
          isValidElement<AriaAttributes>(element)
            ? cloneElement(element, {
                "aria-label":
                  type === "prev" ? `Previous ${label} page` : `Next ${label} page`,
              })
            : element
        }
        disabled={disabled || loading}
        onChange={onChange}
      />
      {loading && <LoadingStatus label={`Loading ${label}…`} showLabel={false} />}
    </Flex>
  );
}
