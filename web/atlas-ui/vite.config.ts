import { fileURLToPath, URL } from "node:url";
import react from "@vitejs/plugin-react";
import { tanstackRouter } from "@tanstack/router-plugin/vite";
import { defineConfig } from "vite";
import { atlasApiContract } from "./apiContract.ts";

const apiProxy = process.env.ATLAS_API_PROXY ?? "http://127.0.0.1:4727";

export default defineConfig({
  plugins: [
    atlasApiContract(),
    tanstackRouter({ target: "react", autoCodeSplitting: true }),
    react(),
  ],
  // Resolve libavoid’s WASM beside its original browser module during development.
  optimizeDeps: { exclude: ["libavoid-js"] },
  build: {
    rolldownOptions: {
      output: {
        // Keep Ant's generated initializers together while bounding its dependencies
        // with the rest of the vendor graph.
        strictExecutionOrder: true,
        codeSplitting: {
          includeDependenciesRecursively: false,
          groups: [
            {
              name: "ant",
              test: /node_modules[\\/]antd[\\/]/,
              priority: 1,
            },
            { name: "vendor", test: /node_modules/, maxSize: 350_000 },
          ],
        },
      },
    },
  },
  server: {
    port: 5173,
    strictPort: false,
    fs: {
      allow: [fileURLToPath(new URL("../..", import.meta.url))],
    },
    proxy: {
      "/api": {
        target: apiProxy,
        changeOrigin: true,
        configure(proxy) {
          proxy.on("proxyReq", (forwarded, incoming) => {
            if (incoming.headers.origin === `http://${incoming.headers.host}`) {
              forwarded.setHeader("Origin", new URL(apiProxy).origin);
            }
          });
        },
      },
    },
  },
});
