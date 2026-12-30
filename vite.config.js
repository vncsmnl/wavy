import { defineConfig } from "vite";

export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  // Safari 16 is the WebKit shipped with macOS 13, the oldest supported system.
  build: { target: ["es2022", "safari16"] },
});
