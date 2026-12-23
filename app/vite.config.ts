import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

// Tauri expects a fixed port in dev and serves ui/dist in release builds.
export default defineConfig({
  root: "ui",
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true, target: "es2022" },
  // `css`: the contrast test reads the real colours.
  // `testTimeout`: the first test of a file also loads the whole app; cut off on a busy machine it takes the rest of the file with it.
  test: { environment: "jsdom", root: "ui", css: true, testTimeout: 30_000 },
});
