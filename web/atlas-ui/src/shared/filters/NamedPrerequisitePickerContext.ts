import { createContext, createElement, useContext, type ComponentType } from "react";
import type { PickerSelection } from "../ui/pickers/SearchPickerModal";

export type NamedPrerequisitePickerProps = {
  open: boolean;
  onCancel: () => void;
  afterClose: () => void;
  onSelect: (selection: PickerSelection) => string | null;
};

export const NamedPrerequisitePickerContext =
  createContext<ComponentType<NamedPrerequisitePickerProps> | null>(null);

export function NamedPrerequisitePickerHost(props: NamedPrerequisitePickerProps) {
  const Picker = useContext(NamedPrerequisitePickerContext);
  return Picker ? createElement(Picker, props) : null;
}
