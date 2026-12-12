import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// The UI lives in ui/; Tauri serves ui/dist from the binary, or this dev
// server while developing (see tauri.conf.json).
export default defineConfig({
  root: "ui",
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { outDir: "dist", emptyOutDir: true, target: "safari16" },
});
