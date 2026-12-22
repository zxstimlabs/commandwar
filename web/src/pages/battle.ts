// The battle page: /battle?scenario=the_ridge&seed=123&side=1 (play the other army)
// or &spectate (AI on both sides). The menu builds these links with battleUrl().
import "../theme.css";
import "../style.css";
import "../table.css";
import "../commanders.css";
import "../council.css";
import { UPDATE_PRIORITY } from "pixi.js";
import { prepareTable } from "../view/table";
import { PACKS } from "../battles";
import { Controller } from "../controller";
import { Hud } from "../hud";
import type { FromWorker, ToWorker } from "../protocol";
import { BattleView } from "../view/battle";

const params = new URLSearchParams(location.search);
const scenario = params.get("scenario") ?? "";
const seed = Number(params.get("seed") ?? Math.floor(Math.random() * 1e9)) >>> 0;
const viewer = Number(params.get("side") ?? 0);
const spectate = params.has("spectate");

const worker = new Worker(new URL("../sim.worker.ts", import.meta.url), { type: "module" });
let controller: Controller | null = null;
const loading = document.getElementById("loading")!;
function startupError(reason: unknown) {
  worker.terminate();
  loading.textContent = `Could not start the battle: ${reason}`;
}
worker.onerror = (event) => {
  if (loading.isConnected) startupError(event.message);
};

worker.onmessage = async (e: MessageEvent<FromWorker>) => {
  const msg = e.data;
  if (msg.type === "error" && loading.isConnected) return startupError(msg.message);
  if (msg.type !== "ready") {
    controller?.onMessage(msg);
    return;
  }
  try {
    const { info } = msg;
    document.title = `${info.name} · CommandWar`;
    const hud = new Hud(info.name, info.era, info.description, info.army_breaks_below);
    const table = await prepareTable(msg.def, viewer);
    const view = await BattleView.create(document.getElementById("map")!, info, viewer, msg.unitFields, msg.contactFields, msg.courierFields, table);
    controller = new Controller(view, worker, info, viewer, hud, msg.leaderFields, spectate);
    hud.log(0, `${info.name}. Seed ${seed}.`, "quiet");
    // Run after Pixi's render callback on the first tick with real unit data.
    view.app.ticker.addOnce(() => {
      document.getElementById("app")!.removeAttribute("aria-busy");
      loading.remove();
    }, undefined, UPDATE_PRIORITY.UTILITY);
    worker.postMessage({ type: "start" } satisfies ToWorker);
  } catch (error) {
    startupError(error);
  }
};

const sides = 2;
const ai = spectate ? [0, 1] : Array.from({ length: sides }, (_, i) => i).filter((i) => i !== viewer);
worker.postMessage({ type: "init", packs: PACKS, scenario, seed, viewer, ai } satisfies ToWorker);
