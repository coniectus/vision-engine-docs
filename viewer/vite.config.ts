import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";
import { bridge } from "./dev-bridge.mjs";
import { readerFiles } from "./reader-files.mjs";
import { translatorFiles } from "./translator-files.mjs";

// Tauri's devUrl names this port. VW_DOCS_PORT lets a test run beside it.
export default defineConfig({
  plugins: [bridge(), translatorFiles(), readerFiles(), react(), tailwindcss()],
  worker: { format: "es" },
  clearScreen: false,
  server: {
    host: "127.0.0.1",
    port: Number(process.env.VW_DOCS_PORT ?? 1420),
    strictPort: true,
    cors: false,
    watch: { ignored: ["**/src-tauri/**", "**/retired/**", "**/docs-shots/**", "**/sim/**", "**/tests/**"] },
  },
});
