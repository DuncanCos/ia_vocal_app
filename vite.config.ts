import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  root: "ui",
  plugins: [react()],
  clearScreen: false,
  server: { port: 1431, strictPort: true, host: process.env.TAURI_DEV_HOST || false },
  build: { outDir: "../dist", emptyOutDir: true, target: "es2022" },
});
