import { Pagination } from "antd";
import { cloneElement, isValidElement, type AriaAttributes } from "react";
import type { SearchPageView } from "../../generated/atlas";

export function EvidencePagination({
  page,
  label,
  current,
  disabled,
  onChange,
}: {
  page: SearchPageView;
  label: string;
  current: number;
  disabled: boolean;
  onChange: (number: number) => void;
}) {
  return (
    <Pagination
      size="small"
      simple
      current={current}
      pageSize={page.size}
      total={page.total}
      showSizeChanger={false}
      itemRender={(_number, type, element) =>
        (type === "prev" || type === "next") && isValidElement<AriaAttributes>(element)
          ? cloneElement(element, {
              "aria-label":
                type === "prev" ? `Previous ${label} page` : `Next ${label} page`,
            })
          : element
      }
      disabled={disabled}
      onChange={onChange}
    />
  );
}
