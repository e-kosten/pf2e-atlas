import { landReadingTarget } from "../records/landReadingTarget";

export function landCharacterTarget(target: HTMLElement) {
  const boundary = target.closest<HTMLElement>(
    '[role="dialog"], .reference-reader__scroll, .atlas-app:not(.atlas-app--document) > .atlas-app__content',
  );
  if (boundary) landReadingTarget(target, boundary);
  else target.scrollIntoView({ block: "nearest" });
}
