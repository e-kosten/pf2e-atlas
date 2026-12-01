import { Button, Dropdown, type MenuProps } from "antd";
import { useRouter } from "@tanstack/react-router";
import { ChevronDown } from "lucide-react";
import { useRef, useState, type KeyboardEvent } from "react";
import { useReferenceRecordNavigation } from "../shared/records/ReferenceHelp";
import type { RecordNavigationView } from "../generated/atlas";
import { AtlasLink } from "./AtlasLink";
import { recordDestination } from "./destinations";
import { useDesktopTab } from "./DesktopTabContext";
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
  const trigger = useRef<HTMLButtonElement>(null);
  const tab = useDesktopTab();
  const activation = tab?.activation ?? 0;
  const [openedAt, setOpenedAt] = useState<number>();
  const open = tab?.active !== false && openedAt === activation;

  function closeToTrigger() {
    setOpenedAt(undefined);
    trigger.current?.focus({ preventScroll: true });
  }

  function openReference(navigation: RecordNavigationView) {
    if (trigger.current)
      onReference?.(navigation.record_key, trigger.current, navigation);
  }

  function dismissByKey(event: KeyboardEvent<HTMLElement>) {
    if (!open || (event.key !== "Escape" && event.key !== "Tab")) return;
    event.stopPropagation();
    if (event.key === "Escape") event.preventDefault();
    closeToTrigger();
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
    <Dropdown
      destroyOnHidden
      // Release the menu's Escape handler when opening the reader.
      transitionName=""
      trigger={["click"]}
      placement="bottomRight"
      // eslint-disable-next-line jsx-a11y/no-autofocus -- Put focus in the menu when the user opens it.
      autoFocus
      open={open}
      onOpenChange={(visible) => setOpenedAt(visible ? activation : undefined)}
      menu={{ "aria-label": "Reference", items, onKeyDown: dismissByKey }}
    >
      <Button
        ref={trigger}
        className="topbar__reference"
        type="text"
        aria-haspopup="menu"
        aria-expanded={open}
        onKeyDown={dismissByKey}
      >
        Reference <ChevronDown size={14} aria-hidden="true" />
      </Button>
    </Dropdown>
  );
}
