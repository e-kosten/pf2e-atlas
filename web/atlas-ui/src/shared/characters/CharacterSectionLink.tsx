import type { ReactNode } from "react";
import { isPrimaryActivation } from "../../app/navigation";
import { landCharacterTarget } from "./landCharacterTarget";

export function CharacterSectionLink({
  targetId,
  children,
}: {
  targetId: string;
  children: ReactNode;
}) {
  return (
    <a
      href={`#${encodeURIComponent(targetId)}`}
      onClick={(event) => {
        if (!isPrimaryActivation(event)) return;
        const target = event.currentTarget.ownerDocument.getElementById(targetId);
        if (!target) return;
        event.preventDefault();
        target.focus({ preventScroll: true });
        landCharacterTarget(target);
      }}
    >
      {children}
    </a>
  );
}
