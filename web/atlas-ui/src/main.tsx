import "antd/dist/reset.css";
import "./styles.css";

import React from "react";
import { createRoot } from "react-dom/client";
import { QueryClientProvider } from "@tanstack/react-query";
import { AtlasApp } from "./app/AtlasApp";
import { createAtlasQueryClient } from "./app/queryClient";

import { createAtlasRouter } from "./app/router";
import { windowsTabsEnabled, macHistoryEnabled } from "./app/desktopBridge";
import { createMacBrowserHistory } from "./app/desktopMacHistory";

const queryClient = createAtlasQueryClient();
const router = windowsTabsEnabled()
  ? null
  : createAtlasRouter(macHistoryEnabled() ? createMacBrowserHistory() : undefined);

createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <QueryClientProvider client={queryClient}>
      <AtlasApp router={router} />
    </QueryClientProvider>
  </React.StrictMode>,
);
