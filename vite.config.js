import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

const rootDir = dirname(fileURLToPath(import.meta.url));

export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/target/**"] } },
  // Safari 16 is the WebKit shipped with macOS 13, the oldest supported system.
  build: {
    target: ["es2022", "safari16"],
    rollupOptions: {
      input: {
        widget: resolve(rootDir, "widget.html"),
        panel: resolve(rootDir, "panel.html"),
      },
    },
  },
  test: {
    environment: "jsdom",
    include: ["src/**/*.test.ts"],
    // Vitest empties stylesheets unless told otherwise, and theme.test.ts reads these.
    css: { include: /(?:base|panel|widget)\.css/ },
  },
});
