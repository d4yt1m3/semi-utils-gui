import { fileURLToPath } from "node:url";

import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

/**
 * Vitest configuration of the desktop frontend.
 *
 * The Vite config of the app itself stays untouched — Tauri relies on a fixed
 * dev server port and on the `dist` layout, neither of which has anything to
 * do with the test runner.
 */
export default defineConfig({
  plugins: [react()],

  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
    },
  },

  test: {
    // The pure unit tests run in plain node; the component test asks for
    // jsdom with a `@vitest-environment jsdom` docblock.
    environment: "node",
    // React resolves `act` from its development build only, so a shell that
    // exports NODE_ENV=production would otherwise break the component test.
    env: { NODE_ENV: "test" },
    setupFiles: ["./src/test/setup.ts"],
    include: ["src/**/*.{test,spec}.{ts,tsx}"],
    // The tests import `describe` / `it` / `expect` from `vitest` explicitly,
    // therefore no global types are needed.
    globals: false,
    reporters: ["default"],
  },
});
