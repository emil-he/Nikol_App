/// <reference types="vitest/config" />
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { fileURLToPath, URL } from "node:url";
import { readdirSync, readFileSync, existsSync } from "node:fs";
import { join } from "node:path";

const host = process.env.TAURI_DEV_HOST;

/**
 * Serve / emit PDF.js runtime assets (wasm image decoders for scanned pages,
 * standard font data) at stable same-origin paths under /pdfjs/. PDF.js loads
 * them by folder URL, so they can't go through Vite's hashed asset pipeline.
 * Same-origin keeps them compatible with the app's CSP (ADR-0008).
 */
function pdfjsAssets(): Plugin {
  const root = fileURLToPath(new URL("./node_modules/pdfjs-dist", import.meta.url));
  const dirs = ["wasm", "standard_fonts"];
  return {
    name: "studyspace-pdfjs-assets",
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const m = /^\/pdfjs\/(wasm|standard_fonts)\/([\w.-]+)$/.exec(req.url ?? "");
        if (!m) return next();
        const file = join(root, m[1]!, m[2]!);
        if (!existsSync(file)) return next();
        res.setHeader("Content-Type", file.endsWith(".wasm") ? "application/wasm" : "application/octet-stream");
        res.end(readFileSync(file));
      });
    },
    generateBundle() {
      for (const d of dirs) {
        const dir = join(root, d);
        if (!existsSync(dir)) continue;
        for (const f of readdirSync(dir)) {
          // QuickJS powers PDF-embedded scripting, which StudySpace never enables: don't ship it.
          if (/^(LICENSE|quickjs)/.test(f)) continue;
          this.emitFile({ type: "asset", fileName: `pdfjs/${d}/${f}`, source: readFileSync(join(dir, f)) });
        }
      }
    },
  };
}

// https://v2.tauri.app/start/frontend/vite/
export default defineConfig({
  plugins: [react(), tailwindcss(), pdfjsAssets()],
  resolve: {
    alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    target: ["safari15", "chrome111"],
    sourcemap: false,
    chunkSizeWarningLimit: 2000,
  },
  test: {
    environment: "jsdom",
    globals: true,
    setupFiles: ["./src/test/setup.ts"],
    // Agent worktrees live under .claude/; never pick up their tests.
    exclude: ["**/node_modules/**", "**/dist/**", "**/.claude/**", "src-tauri/**"],
    // Only the design tokens are loaded (as raw text) for the contrast/consistency test.
    css: { include: [/styles[\\/]tokens\.css/] },
  },
});
