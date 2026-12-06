import { createFileRoute } from "@tanstack/react-router";
import { useState } from "react";
import { traverseContextualBack } from "../app/desktopMacHistory";
import { characterDestination } from "../app/destinations";
import { useAtlasRouter } from "../app/router";
import {
  characterAbilityView,
  type CharacterAbilityView,
  routeSearch,
} from "../app/routeSearch";
import { CharacterPage } from "../features/parties/CharacterPage";

export const Route = createFileRoute("/characters/$characterKey/")({
  ...routeSearch("character"),
  staticData: { section: "characters" },
  component: Page,
});

function Page() {
  const { characterKey } = Route.useParams();
  const view = Route.useSearch({ select: characterAbilityView });
  const router = useAtlasRouter();
  const [session] = useState(() => crypto.randomUUID());
  const base = characterDestination(characterKey);
  const baseHref = router.buildLocation(base).href;
  const listHref = router.buildLocation(
    characterDestination(characterKey, { kind: "links" }),
  ).href;

  function ownedTrail() {
    const { href, state } = router.history.location;
    const trail = state.atlasCharacterLinks;
    if (
      trail?.session !== session ||
      (trail.origin.href !== baseHref && trail.origin.href !== listHref)
    )
      return;
    const frameIndex = trail.origin.index + trail.frames.length;
    const nestedCount = state.__TSR_index - frameIndex;
    // A narrow rule preview pushes a contextual entry at the same URL.
    const nested =
      nestedCount > 0 ? (state.atlasContextualSteps?.slice(-nestedCount) ?? []) : [];
    if (
      nested.length === nestedCount &&
      nested.every(
        (step, index) =>
          step.index === frameIndex + index + 1 && step.baseHref === href,
      )
    )
      return { trail, frameIndex, nested };
  }

  function close(whole: boolean) {
    const owned = ownedTrail();
    const trail = owned?.trail;
    if (
      owned &&
      trail &&
      (!whole || trail.origin.href === baseHref) &&
      router.history.canGoBack()
    ) {
      const target = whole ? trail.origin.index : owned.frameIndex - 1;
      traverseContextualBack(router.history, target, (entry) => {
        const { state } = entry;
        if (state.__TSR_index === trail.origin.index)
          return (
            entry.href === trail.origin.href && state.__TSR_key === trail.origin.key
          );
        const entryTrail = state.atlasCharacterLinks;
        const depth = Math.min(
          state.__TSR_index - trail.origin.index,
          trail.frames.length,
        );
        const contextual = owned.nested.find(
          (step) => step.index === state.__TSR_index,
        );
        return (
          entryTrail?.session === session &&
          entryTrail.origin.index === trail.origin.index &&
          entryTrail.frames.length === depth &&
          entryTrail.frames.every((id, index) => id === trail.frames[index]) &&
          (!contextual ||
            state.atlasContextualSteps?.some((step) => step.id === contextual.id) ===
              true)
        );
      });
      return;
    }
    void router.navigate({ ...base, replace: true, resetScroll: false });
  }

  const trail = view?.kind === "find" ? ownedTrail()?.trail : undefined;
  const canReturnToReview = Boolean(
    trail &&
    router.history.canGoBack() &&
    (trail.frames.length > 1 || trail.origin.href === listHref),
  );
  return (
    <CharacterPage
      characterKey={characterKey}
      navigation={{
        view,
        canReturnToReview,
        open(next: CharacterAbilityView) {
          const current = router.latestLocation;
          const previous = characterAbilityView(current.search);
          const replace = Boolean(previous && previous.kind !== "links");
          const trail = ownedTrail()?.trail;
          void router.navigate({
            ...characterDestination(characterKey, next),
            replace,
            resetScroll: false,
            state: {
              atlasCharacterLinks: replace
                ? trail
                : {
                    session,
                    origin: trail?.origin ?? {
                      href: current.href,
                      index: current.state.__TSR_index,
                      key: current.state.__TSR_key,
                    },
                    frames: [...(trail?.frames ?? []), crypto.randomUUID()],
                  },
            },
          });
        },
        back: () => close(false),
        close: () => close(true),
      }}
    />
  );
}
