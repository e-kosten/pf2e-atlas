import { ReferencePreviews } from "./ReferencePreviews";
import { RouterProvider } from "@tanstack/react-router";
import { DesktopTabs } from "./DesktopTabs";
import { windowsTabsEnabled } from "./desktopBridge";
import { atlasRouter } from "./router";

export function AtlasApp() {
  const { pathname, search, hash } = window.location;
  return (
    <ReferencePreviews>
      {windowsTabsEnabled() ? (
        <DesktopTabs initialHref={pathname + search + hash} />
      ) : (
        <RouterProvider router={atlasRouter} />
      )}
    </ReferencePreviews>
  );
}
