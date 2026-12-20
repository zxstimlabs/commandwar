import { defineConfig } from "vite";

export default defineConfig({
  // Relative asset paths, so the built site works from any folder or subpath.
  base: "./",
  server: {
    // Era and scenario files live in ../data and are imported as raw text.
    fs: { allow: [".."] },
  },
  worker: { format: "es" },
  build: { target: "es2022" },
});
