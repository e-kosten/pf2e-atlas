import { useQueryClient } from "@tanstack/react-query";
import { AtlasTooltip } from "../shared/ui/AtlasTooltip";
import { useDesktopTab } from "./DesktopTabContext";
import { DesktopSettingsControls } from "./DesktopSettings";
import { DesktopHistoryControls } from "./DesktopHistoryControls";
import { readDesktopAttachment } from "./desktopBridge";
import { Link, useRouter, type LinkOptions } from "@tanstack/react-router";
import { AtlasLink } from "./AtlasLink";
import type { AtlasSection } from "./router";
import {
  searchDestination,
  listsDestination,
  encountersDestination,
} from "./destinations";
import { Monitor, Moon, Sun } from "lucide-react";
import { useRef, useState, useSyncExternalStore } from "react";
import {
  getCompatibilityFailure,
  subscribeCompatibilityFailures,
} from "../api/compatibility";
import { reloadFrontend } from "../shared/browser/reloadFrontend";
import { AtlasConnectionError, availabilityFor } from "../api/availability";
import { errorExplanation } from "../shared/feedback/errorMessages";
import { GlobalFeedback } from "../shared/feedback/GlobalFeedback";
import { Alert, Button, Menu, Popover, Segmented, Space, Typography } from "antd";
import type { MenuProps } from "antd";
import { restoreOverlayFocus } from "../shared/ui/overlays/restoreOverlayFocus";
import type { AppReadinessView } from "../generated/atlas";
import type {
  ColorSchemePreference,
  ResolvedColorScheme,
} from "../shared/theme/atlasTheme";
import { CharactersMenu } from "./CharactersMenu";
import { ReferenceMenu } from "./ReferenceMenu";
import { AtlasMark } from "../shared/branding/AtlasMark";

type AppShellProps = {
  activeView: AtlasSection;
  searchReturnDestination?: ReturnType<typeof searchDestination> &
    Pick<LinkOptions, "hash" | "state" | "resetScroll">;
  colorScheme: ColorSchemePreference;
  onColorSchemeChange: (preference: ColorSchemePreference) => void;
  resolvedColorScheme: ResolvedColorScheme;
  readiness: AppReadinessView | undefined;
  readinessError: Error | null;
  checkingReadiness: boolean;
  onCheckReadiness: () => void;
  children: React.ReactNode;
};
export function AppShell({
  activeView,
  searchReturnDestination = searchDestination(),
  colorScheme,
  onColorSchemeChange,
  resolvedColorScheme,
  readiness,
  readinessError,
  checkingReadiness,
  onCheckReadiness,
  children,
}: AppShellProps) {
  const router = useRouter();
  const tab = useDesktopTab();
  const mainId = tab && !tab.active ? "atlas-main-" + tab.id : "atlas-main";
  const contentRef = useRef<HTMLDivElement>(null);
  const [themeOpen, setThemeOpen] = useState(false);
  const themeTrigger = useRef<HTMLButtonElement>(null);
  const themeContent = useRef<HTMLDivElement>(null);
  const selectedView = activeView;
  const compatibilityFailure = useSyncExternalStore(
    subscribeCompatibilityFailures,
    getCompatibilityFailure,
  );
  const availability = availabilityFor(useQueryClient());
  const availabilityFailure = useSyncExternalStore(
    availability.subscribe,
    availability.visible,
  );
  const connectionFailure =
    availabilityFailure instanceof AtlasConnectionError ? availabilityFailure : null;
  const destinations = [
    {
      key: "search",
      label: "Search",
      destination: searchReturnDestination,
    },
    {
      key: "lists",
      label: "Lists",
      destination: listsDestination(),
    },
    {
      key: "encounters",
      label: "Encounters",
      destination: encountersDestination(),
    },
  ];
  const navItems: MenuProps["items"] = destinations.map((destination) => ({
    key: destination.key,
    className: selectedView === destination.key ? "topbar__current" : undefined,
    label: (
      <Link
        {...destination.destination}
        aria-current={selectedView === destination.key ? "page" : undefined}
        activeProps={{ "aria-current": undefined }}
      >
        {destination.label}
      </Link>
    ),
  }));
  const onNavClick: MenuProps["onClick"] = ({ key, domEvent }) => {
    if (
      domEvent.type !== "keydown" ||
      (domEvent.target instanceof Element && domEvent.target.closest("a")) ||
      domEvent.metaKey ||
      domEvent.ctrlKey ||
      domEvent.altKey ||
      domEvent.shiftKey
    )
      return;
    const destination = destinations.find(
      (destination) => destination.key === key,
    )?.destination;
    if (destination) void router.navigate(destination);
  };
  const availabilityError =
    availabilityFailure || readinessError || readiness?.status === "blocked";
  const connectionLost =
    !!connectionFailure || readinessError instanceof AtlasConnectionError;
  const appAvailabilityError =
    (availabilityFailure && "appError" in availabilityFailure
      ? availabilityFailure.appError
      : undefined) ??
    readiness?.workspace_error ??
    readiness?.reference_error;
  const workspaceUnavailable =
    readiness?.workspace_error !== undefined ||
    appAvailabilityError?.code === "workspace_access_failed" ||
    appAvailabilityError?.code === "workspace_maintenance_required";
  const availabilityTitle = connectionLost
    ? "Unable to connect to Atlas"
    : workspaceUnavailable
      ? "Workspace unavailable"
      : readinessError
        ? "Atlas unavailable"
        : "Reference unavailable";
  const availabilityHelp = connectionLost
    ? undefined
    : errorExplanation(appAvailabilityError ?? readinessError);
  return (
    <div
      className={`atlas-app${activeView === "reference" ? " atlas-app--document" : activeView === "search" ? " atlas-app--search" : ""}`}
      data-theme={resolvedColorScheme}
    >
      <Typography.Link
        className="skip-link"
        href={"#" + mainId}
        onClick={(event) => {
          if (readDesktopAttachment()?.historyNavigation) event.preventDefault();
          contentRef.current?.focus();
        }}
      >
        Skip to main content
      </Typography.Link>
      <header className="topbar">
        <AtlasLink
          {...searchReturnDestination}
          className="topbar__brand"
          style={{ color: "var(--brand-text)" }}
          aria-label="PF2e Atlas"
        >
          <AtlasMark />
          <span>PF2e Atlas</span>
        </AtlasLink>
        <div className="topbar__navigation">
          <div className="topbar__sections">
            <Menu
              aria-label="Atlas views"
              className="topbar__nav"
              disabledOverflow
              items={navItems}
              mode="horizontal"
              onClick={onNavClick}
              selectedKeys={[selectedView]}
              theme={resolvedColorScheme}
            />
            <CharactersMenu active={selectedView === "characters"} />
          </div>
          <ReferenceMenu />
        </div>
        <div className="action-group topbar__actions">
          <DesktopHistoryControls />
          <Popover
            trigger="click"
            open={themeOpen}
            onOpenChange={(open) => {
              setThemeOpen(open);
              if (!open)
                restoreOverlayFocus(themeTrigger.current, themeContent.current);
            }}
            placement="bottom"
            title="Theme"
            content={
              <div ref={themeContent}>
                <Space orientation="vertical" size="small">
                  <Segmented
                    aria-label="Appearance"
                    value={colorScheme}
                    onChange={onColorSchemeChange}
                    options={[
                      { value: "system", label: "System" },
                      { value: "light", label: "Light" },
                      { value: "dark", label: "Dark" },
                    ]}
                  />
                </Space>
              </div>
            }
          >
            <AtlasTooltip title="Theme" suspended={themeOpen}>
              <Button
                ref={themeTrigger}
                aria-label="Theme"
                icon={
                  colorScheme === "system" ? (
                    <Monitor size={18} />
                  ) : colorScheme === "light" ? (
                    <Sun size={18} />
                  ) : (
                    <Moon size={18} />
                  )
                }
              />
            </AtlasTooltip>
          </Popover>
          <DesktopSettingsControls />
        </div>
      </header>
      {readiness?.saved_writes_paused && (
        <Alert
          banner
          type="info"
          role="status"
          title="Editing is temporarily paused while Atlas updates the workspace."
        />
      )}
      <GlobalFeedback>
        {compatibilityFailure && (
          <Alert
            className="error-banner"
            type="warning"
            role="status"
            banner
            showIcon
            title={
              <>
                Reload Atlas to continue.{" "}
                <Typography.Text type="secondary">
                  Copy any unsaved edits first.
                </Typography.Text>
              </>
            }
            action={
              <Button size="small" onClick={reloadFrontend}>
                Reload page
              </Button>
            }
          />
        )}
        {availabilityError && !compatibilityFailure && (
          <Alert
            className="error-banner"
            type={connectionLost || readinessError ? "error" : "warning"}
            role={connectionLost || readinessError ? "alert" : "status"}
            showIcon
            banner
            title={
              <>
                {availabilityTitle}
                {availabilityHelp && (
                  <>
                    .{" "}
                    <Typography.Text type="secondary">
                      {availabilityHelp}
                    </Typography.Text>
                  </>
                )}
              </>
            }
            action={
              <Button
                size="small"
                loading={checkingReadiness}
                onClick={onCheckReadiness}
              >
                Retry
              </Button>
            }
          />
        )}
      </GlobalFeedback>
      <div className="atlas-app__content" id={mainId} ref={contentRef} tabIndex={-1}>
        {children}
      </div>
    </div>
  );
}
