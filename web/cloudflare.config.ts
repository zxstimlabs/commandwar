// The game is a static site: an assets-only Cloudflare Worker serving web/dist.
// Each long-lived branch has its own Worker and domain, picked with `--mode`:
//
//   main      production (the default)   commandwar.com
//   beta      --mode beta                 beta.commandwar.com, for testers
//   develop   --mode develop              develop.commandwar.com, everyday work
//
// CI deploys each branch when it is pushed. From a maintainer's machine, run
// `bun run build`, then `bun run deploy`, `deploy:beta` or `deploy:develop`;
// only these full deploys change a Worker's domains.
import { defineConfig } from "cf/config";

const sites = {
  production: { name: "commandwar", domains: ["commandwar.com", "www.commandwar.com"] },
  beta: { name: "commandwar-beta", domains: ["beta.commandwar.com"] },
  develop: { name: "commandwar-develop", domains: ["develop.commandwar.com"] },
};

export default defineConfig(({ mode }) => {
  // Without --mode, and in local tools' own modes, this is the production site.
  const key = mode === undefined || mode === "development" || mode === "test" ? "production" : mode;
  if (!Object.hasOwn(sites, key)) {
    // A typo must never fall through to production.
    throw new Error(`Unknown mode "${mode}": use production, beta or develop.`);
  }
  const site = sites[key as keyof typeof sites];
  return { worker: { ...site, compatibilityDate: "2026-12-20" } };
});
