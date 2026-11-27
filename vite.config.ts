import { resolve } from "node:path";
import { defineConfig } from "vite";

const uiRoot = resolve(__dirname, "apps/daemon/ui");

export default defineConfig({
  root: uiRoot,
  base: "./",
  clearScreen: false,
  server: {
    port: 1422,
    strictPort: true,
  },
  build: {
    outDir: resolve(__dirname, "apps/daemon/dist"),
    emptyOutDir: true,
    target: "safari15",
    minify: "esbuild",
    assetsInlineLimit: 4096,
    rollupOptions: {
      input: {
        hud: resolve(uiRoot, "hud.html"),
        overlay: resolve(uiRoot, "overlay.html"),
        settings: resolve(uiRoot, "settings.html"),
      },
    },
  },
});
