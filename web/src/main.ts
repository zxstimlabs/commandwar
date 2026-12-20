import "./style.css";
import napoleonic from "../../data/eras/napoleonic.ron?raw";
import roman from "../../data/eras/roman.ron?raw";
import theBrook from "../../data/scenarios/the_brook.ron?raw";
import theRidge from "../../data/scenarios/the_ridge.ron?raw";
import { Controller } from "./controller";
import { Hud } from "./hud";
import type { FromWorker, ToWorker } from "./protocol";
import { BattleView } from "./view/battle";

/** Playable battles; the first is the default. */
const BATTLES: Record<string, { era: string; scenario: string }> = {
  the_brook: { era: roman, scenario: theBrook },
  the_ridge: { era: napoleonic, scenario: theRidge },
};

// URL options: ?battle=the_ridge  ?seed=123  ?side=1 (play the other army)  ?spectate (AI on both sides)
const params = new URLSearchParams(location.search);
const battle = BATTLES[params.get("battle") ?? ""] ?? Object.values(BATTLES)[0];
const seed = Number(params.get("seed") ?? Math.floor(Math.random() * 1e9)) >>> 0;
const viewer = Number(params.get("side") ?? 0);
const spectate = params.has("spectate");

const worker = new Worker(new URL("./sim.worker.ts", import.meta.url), { type: "module" });
let controller: Controller | null = null;

worker.onmessage = async (e: MessageEvent<FromWorker>) => {
  const msg = e.data;
  if (msg.type === "ready") {
    const { info } = msg;
    document.title = `${info.name} · CommandWar`;
    const hud = new Hud(info.name, info.era, info.description, info.army_breaks_below);
    const view = await BattleView.create(document.getElementById("map")!, info, viewer, msg.unitFields, msg.courierFields);
    controller = new Controller(view, worker, info, viewer, hud);
    document.getElementById("loading")?.remove();
    hud.log(0, `${info.name}. Seed ${seed}.`, "quiet");
    return;
  }
  if (msg.type === "error" && !controller) {
    document.getElementById("loading")!.textContent = `Could not start the battle: ${msg.message}`;
    return;
  }
  controller?.onMessage(msg);
};

const sides = 2;
const ai = spectate ? [0, 1] : Array.from({ length: sides }, (_, i) => i).filter((i) => i !== viewer);
worker.postMessage({ type: "init", era: battle.era, scenario: battle.scenario, seed, viewer, ai } satisfies ToWorker);
