import path from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

const host = process.env.TAURI_DEV_HOST;

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [react(), tailwindcss()],

  resolve: {
    alias: {
      "@": path.resolve(__dirname, "./src"),
    },
  },

  // Tauri expects a fixed port and fails if it is not available.
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },

  // Produce output that Tauri can consume.
  build: {
    target: "esnext",
    minify: process.env.TAURI_ENV_DEBUG ? false : ("esbuild" as const),
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
    outDir: "dist",
    emptyOutDir: true,
    rollupOptions: {
      output: {
        // Split the heavy editor / UI vendor code into stable chunks so the
        // app shell stays small and cacheable.
        manualChunks(id: string) {
          if (!id.includes("node_modules")) return undefined;
          if (/node_modules\/(@codemirror|@lezer|@uiw|codemirror)\//.test(id)) {
            return "codemirror";
          }
          if (id.includes("node_modules/@radix-ui/")) return "radix";
          if (
            /node_modules\/(react|react-dom|scheduler)\//.test(id) &&
            !id.includes("lucide-react")
          ) {
            return "react";
          }
          if (id.includes("node_modules/lucide-react/")) return "icons";
          return "vendor";
        },
      },
    },
  },
}));
