import type { MenuProps } from "antd";
import { useRouter } from "@tanstack/react-router";
import { useReferenceRecordNavigation } from "../shared/records/ReferenceHelp";
import type { RecordNavigationView } from "../generated/atlas";
import { AtlasLink } from "./AtlasLink";
import { recordDestination } from "./destinations";
import { TopbarDropdown, useTopbarDropdown } from "./TopbarDropdown";
import { isPrimaryActivation } from "./navigation";

const referenceGroups: {
  label: string;
  inDrawer: boolean;
  links: { label: string; recordKey: string; page?: string }[];
}[] = [
  {
    label: "At the table",
    inDrawer: true,
    links: [
      {
        label: "GM Screen",
        recordKey: "journals:S55aqwWIzpQRFhcq",
        page: "5BusDmtal9AuGPL9",
      },
      {
        label: "Player Screen",
        recordKey: "journals:S55aqwWIzpQRFhcq",
        page: "a7RGk2IiPaC3bLkf",
      },
    ],
  },
  {
    label: "Character options",
    inDrawer: false,
    links: [
      { label: "Ancestries", recordKey: "journals:45SK8rdbbxvEHfMn" },
      { label: "Classes", recordKey: "journals:kzxu2dI7tFxv6Ix6" },
      { label: "Archetypes", recordKey: "journals:vx5FGEG34AxI2dow" },
    ],
  },
];

export function ReferenceMenu() {
  const router = useRouter();
  const onReference = useReferenceRecordNavigation();
  const {
    trigger: triggerRef,
    closeToTrigger,
    open,
    onOpenChange,
    dismissByKey,
  } = useTopbarDropdown();

  function openReference(navigation: RecordNavigationView) {
    if (triggerRef.current)
      onReference?.(navigation.record_key, triggerRef.current, navigation);
  }

  const items: MenuProps["items"] = referenceGroups.map(
    ({ label, inDrawer, links }) => ({
      type: "group",
      label,
      children: links.map(({ label, recordKey, page }) => {
        const navigation: RecordNavigationView = {
          record_key: recordKey,
          embedded_path: page
            ? [{ collection: "/pages", identity: { Stable: page } }]
            : [],
          field: null,
          passage: null,
          source_fingerprint: null,
        };
        const destination = recordDestination({
          recordKey,
          selection: navigation,
        });
        const openInDrawer = inDrawer && onReference;
        return {
          key: label,
          label: (
            <AtlasLink
              {...destination}
              tabIndex={-1}
              onClick={(event) => {
                if (!isPrimaryActivation(event)) return;
                closeToTrigger();
                if (openInDrawer) {
                  event.preventDefault();
                  event.stopPropagation();
                  openReference(navigation);
                }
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
            if (openInDrawer) {
              openReference(navigation);
            } else {
              void router.navigate(destination);
            }
          },
        };
      }),
    }),
  );
  return (
    <TopbarDropdown
      label="Reference"
      className="topbar__reference"
      items={items}
      triggerRef={triggerRef}
      open={open}
      onOpenChange={onOpenChange}
      dismissByKey={dismissByKey}
    />
  );
}
