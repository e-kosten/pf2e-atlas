import { ReferencePreviews } from "../app/ReferencePreviews";
import { useLayoutEffect, useState, type ReactNode } from "react";
import { RouterContextProvider } from "@tanstack/react-router";
import { createAtlasRouter, type AtlasRouter } from "../app/router";
export const atlasRouter = createAtlasRouter();

/** Isolated feature tests use the application router without rendering its pages. */
export function RouterTestContext({
  children,
  router = atlasRouter,
}: {
  children: ReactNode;
  router?: AtlasRouter;
}) {
  useState(() => {
    router.updateLatestLocation();
    return null;
  });
  useLayoutEffect(() => {
    const unsubscribe = router.history.subscribe(() => {
      void router.load();
    });
    void router.load();
    return unsubscribe;
  }, [router]);
  return (
    <ReferencePreviews>
      <RouterContextProvider router={router}>{children}</RouterContextProvider>
    </ReferencePreviews>
  );
}
