import { createContext, createElement, useContext, type ComponentType } from "react";
import type { ContributionRole, ProgressionLinkType } from "../../generated/atlas";
import type { PickerSelection } from "../ui/pickers/SearchPickerModal";

export type ProgressionFromPickerProps = {
  open: boolean;
  linkTypes: ProgressionLinkType[];
  contributionRole?: ContributionRole;
  onCancel: () => void;
  afterClose: () => void;
  onSelect: (selection: PickerSelection) => string | null;
};

export const ProgressionFromPickerContext =
  createContext<ComponentType<ProgressionFromPickerProps> | null>(null);

export function ProgressionFromPickerHost(props: ProgressionFromPickerProps) {
  const Picker = useContext(ProgressionFromPickerContext);
  return Picker ? createElement(Picker, props) : null;
}
