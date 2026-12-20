import { resolve } from "node:path";
import { defineConfig } from "vite";

export default defineConfig({
  // Relative asset paths, so the built site works from any folder or subpath.
  base: "./",
  server: {
    // War Packs live in ../packs and are bundled as raw text.
    fs: { allow: [".."] },
  },
  worker: { format: "es" },
  build: {
    target: "es2022",
    rolldownOptions: {
      input: {
        index: resolve(import.meta.dirname, "index.html"),
        battle: resolve(import.meta.dirname, "battle.html"),
        brandkit: resolve(import.meta.dirname, "brandkit.html"),
      },
    },
  },
});
