import type { SelectProps } from "antd";
import type { ComponentPropsWithRef } from "react";
import { literalInputProps } from "../forms/literalInputProps";

function SelectSearchInput(props: ComponentPropsWithRef<"input">) {
  return <input {...props} autoCorrect={literalInputProps.autoCorrect} />;
}

export const searchableSelectProps = {
  autoComplete: literalInputProps.autoComplete,
  components: { input: SelectSearchInput },
} satisfies Pick<SelectProps, "autoComplete" | "components">;
