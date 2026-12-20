// The game is a static site: an assets-only Cloudflare Worker serving web/dist.
// Deploy with `bun run deploy` (after `bun run build`); CI does the same on main.
import { defineConfig } from "cf/config";

export default defineConfig({
  worker: {
    name: "commandwar",
    compatibilityDate: "2026-12-20",
    domains: ["commandwar.com", "www.commandwar.com"],
  },
});
