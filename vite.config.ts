import { defineConfig } from "vite";

// Tauri serves the built frontend from disk; no dev server is needed for the
// production app, and there is no proxy because the Rust side makes every
// provider request (CSP stays closed, no CORS, keys never reach the webview).
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    // The agent sandbox serves the app through a proxied preview host, and Vite
    // rejects unknown Host headers by default. Publishing the built app through
    // `vite preview` is how the UI is inspected in-browser.
    allowedHosts: true,
  },
  preview: { allowedHosts: true },
  build: {
    target: "es2022",
    minify: "esbuild",
    sourcemap: false,
    outDir: "dist",
    emptyOutDir: true,
  },
});
