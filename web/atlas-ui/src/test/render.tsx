import { render, type RenderOptions } from "@testing-library/react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { RouterContextProvider } from "@tanstack/react-router";
import { type ReactNode } from "react";
import { atlasRouter } from "./router";

/** Supply providers for isolated controls without mounting the application shell. */
export function renderWithAtlas(
  ui: ReactNode,
  { wrapper: Wrapper, ...options }: RenderOptions = {},
) {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(ui, {
    ...options,
    wrapper: ({ children }) => (
      <QueryClientProvider client={client}>
        <RouterContextProvider router={atlasRouter}>
          {Wrapper ? <Wrapper>{children}</Wrapper> : children}
        </RouterContextProvider>
      </QueryClientProvider>
    ),
  });
}
