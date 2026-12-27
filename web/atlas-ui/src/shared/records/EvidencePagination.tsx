import { Flex } from "antd";
import type { SearchPageView } from "../../generated/atlas";
import { PageNavigation } from "../search/PageNavigation";
import { LoadingStatus } from "../ui/LoadingStatus";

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
      <PageNavigation
        label={label}
        page={page}
        pending={loading}
        disabled={disabled}
        onChange={onChange}
      />
      {loading && <LoadingStatus label={`Loading ${label}…`} showLabel={false} />}
    </Flex>
  );
}
