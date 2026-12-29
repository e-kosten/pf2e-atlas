import { ReferencePreviews } from "./ReferencePreviews";
import { RouterProvider } from "@tanstack/react-router";
import { DesktopTabs } from "./DesktopTabs";
import type { AtlasRouter } from "./router";

export function AtlasApp({ router }: { router: AtlasRouter | null }) {
  const { pathname, search, hash } = window.location;
  return (
    <ReferencePreviews>
      {!router ? (
        <DesktopTabs initialHref={pathname + search + hash} />
      ) : (
        <RouterProvider router={router} />
      )}
    </ReferencePreviews>
  );
}
