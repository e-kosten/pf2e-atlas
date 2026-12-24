import type { ProgressionTarget } from "./progressionLocation";
import { useQuery } from "@tanstack/react-query";
import { useRouter, useRouterState } from "@tanstack/react-router";
import { useDesktopTab } from "./DesktopTabContext";
import type {
  ProgressionFocus,
  ProgressionMode,
  ProgressionResultsOrigin,
} from "./progressionLocation";
import { AtlasLink } from "./AtlasLink";
import {
  charactersDestination,
  partiesDestination,
  progressionDestination,
  progressionResultsDestination,
} from "./destinations";
import { isPrimaryActivation } from "./navigation";
import { TopbarDropdown, useTopbarDropdown } from "./TopbarDropdown";

export function CharactersMenu({ active }: { active: boolean }) {
  const router = useRouter();
  const tab = useDesktopTab();
  const { data: lastSubject } = useQuery<{
    subject: ProgressionTarget;
    mode?: ProgressionMode;
    focus?: ProgressionFocus;
    visit: string;
    resultsOrigin?: ProgressionResultsOrigin;
  }>({
    queryKey: ["progression-return", tab?.id ?? "browser"],
    enabled: false,
    staleTime: Infinity,
  });
  const progression = lastSubject
    ? {
        ...progressionDestination(
          lastSubject.subject,
          lastSubject.mode,
          lastSubject.focus,
        ),
        resetScroll: false,
        state: {
          atlasProgressionVisit: lastSubject.visit,
          atlasProgressionResultsOrigin: lastSubject.resultsOrigin,
        },
      }
    : progressionResultsDestination();
  const {
    trigger: triggerRef,
    closeToTrigger,
    open,
    onOpenChange,
    dismissByKey,
  } = useTopbarDropdown();
  const current = useRouterState({
    select: (state) => {
      if (!active) return undefined;
      if (state.matches.some((match) => match.routeId === "/characters/progression"))
        return "progression";
      if (state.matches.some((match) => match.routeId === "/parties")) return "parties";
      return "characters";
    },
  });
  const entries = [
    {
      key: "characters",
      label: "All characters",
      destination: charactersDestination(),
    },
    { key: "parties", label: "Parties", destination: partiesDestination() },
    { key: "progression", label: "Progression", destination: progression },
  ];
  return (
    <TopbarDropdown
      label="Characters"
      className="topbar__characters"
      active={active}
      selectedKeys={current ? [current] : []}
      triggerRef={triggerRef}
      open={open}
      onOpenChange={onOpenChange}
      dismissByKey={dismissByKey}
      items={entries.map(({ key, label, destination }) => ({
        key,
        label: (
          <AtlasLink
            {...destination}
            tabIndex={-1}
            aria-current={key === current ? "page" : undefined}
            activeProps={{ "aria-current": undefined }}
            onClick={(event) => {
              if (isPrimaryActivation(event)) closeToTrigger();
            }}
          >
            {label}
          </AtlasLink>
        ),
        onClick: ({ domEvent }) => {
          if (
            domEvent.type !== "keydown" ||
            (domEvent.target instanceof Element && domEvent.target.closest("a")) ||
            !isPrimaryActivation(domEvent)
          )
            return;
          domEvent.preventDefault();
          closeToTrigger();
          void router.navigate(destination);
        },
      }))}
    />
  );
}
