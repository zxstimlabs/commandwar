import type { TableArt } from "./battles";
import type { BattleInfo } from "./generated/BattleInfo";
import type { SideSummary } from "./protocol";
import type { Commanders } from "./commanders";
import { esc, type SelectionDetail } from "./hud";
import { insignia } from "./insignia";
import { STATE_NAMES, type UnitTable } from "./view/battle";

const el = (id: string) => document.getElementById(id)!;
const btn = (id: string) => el(id) as HTMLButtonElement;
const percent = (n: number) => Math.round(100 * Math.max(0, Math.min(n, 1))) + "%";
const number = (n: number) => Math.round(n).toLocaleString();
const paint = (node: HTMLElement, cell: number) => {
  node.style.backgroundPosition = `${cell % 4 * 100 / 3}% ${Math.floor(cell / 4) * 100 / 3}%`;
};
function meter(name: string, value: string, state: number, tone = "") {
  return `<span class="gauge ${tone}"><span>${name}</span><b>${value}</b><i style="--fill:${percent(state)}"></i></span>`;
}

type Pane = "troops" | "commands" | "brief" | "log" | "help" | "selection";
type Order = "march" | "attack";
interface Controls {
  pick: (slots: number[], add: boolean) => void;
  general: () => void;
  hold: () => void;
  beforeOrder: () => void;
}

/** The lower console is an alternate presentation of the same commands and reports. */
export class Council {
  private readonly art: NonNullable<TableArt["portraits"]>;
  private readonly groups: { button: HTMLButtonElement; slots: number[] }[] = [];
  private readonly tabs: HTMLButtonElement[];
  private readonly actions: HTMLButtonElement[];
  private readonly portrait: HTMLElement;
  private readonly readout: HTMLElement;
  private readonly dispatch: HTMLElement;
  private lastSelection = "";
  private lastCard = "";
  private page: Pane = "troops";
  target?: Order;

  constructor(
    private readonly info: BattleInfo,
    typeKeys: string[],
    private readonly viewer: number,
    private readonly table: TableArt,
    private readonly commanders: Commanders,
    controls: Controls,
    private readonly spectate: boolean,
  ) {
    this.art = table.portraits!;
    const side = el("side");
    side.prepend((el("council") as HTMLTemplateElement).content);
    side.style.setProperty("--faction", info.sides[viewer].color);
    el("brief").append(el("briefing").parentElement!, el("army"));
    el("help").classList.add("open");
    el("help-toggle").hidden = true;
    this.portrait = el("portrait");
    this.readout = el("readout");
    this.dispatch = el("dispatch");
    this.portrait.onclick = () => this.show(this.lastSelection && this.lastSelection !== "general" ? "selection" : "brief");
    this.tabs = Array.from(el("council-nav").querySelectorAll("button"));
    for (const tab of this.tabs) {
      const page = tab.dataset.pane as Pane;
      tab.insertAdjacentHTML("afterbegin", insignia(page));
      tab.onclick = () => this.show(page);
      if (page === "commands" && !info.leaders.length) tab.hidden = true;
    }

    const actions = el("actions");
    const calls = Array.from(el("calls").querySelectorAll("button"), (call, i) => {
      const shortcut = call.cloneNode(true) as HTMLButtonElement;
      shortcut.id = "call-" + i;
      shortcut.dataset.icon = table.signal_icons?.[info.signals[i].key] ?? "commands";
      shortcut.onclick = () => call.click();
      return shortcut;
    });
    actions.prepend(btn("original"), btn("compact"), ...calls);
    actions.append(btn("left"), btn("right"), btn("form"));
    el("planning").remove();
    const dispatches = document.createElement("div");
    dispatches.id = "wing-orders";
    const instructions = document.createElement("p");
    instructions.textContent = spectate ? "Reports from the wing commanders." : "Choose a commander to assign a task, mark its objective on the map and set when it should begin.";
    dispatches.append(instructions, el("signals"), el("command-news"));
    el("commands").append(dispatches);
    // Keep the existing commander editor intact and give each leader a portrait.
    el("roster").querySelectorAll("button").forEach((button, i) => {
      const icon = document.createElement("i");
      paint(icon, this.art.leaders[viewer]?.[i] ?? this.art.unknown);
      button.prepend(icon);
    });
    this.actions = Array.from(actions.querySelectorAll("button"));
    const labels: Record<string, string> = { left: "Turn left", right: "Turn right", form: "Formation" };
    const keys: Record<string, string> = { left: "Q", right: "E", form: "R", hold: "H", general: "G" };
    for (const b of this.actions) {
      const key = keys[b.id];
      const symbol = b.dataset.icon ?? b.id;
      b.innerHTML = insignia(symbol) + `<span>${esc(labels[b.id] ?? b.textContent ?? "")}</span>` + (key ? `<kbd>${key}</kbd>` : "");
    }
    btn("muster").onclick = () => controls.pick(this.groups.flatMap(g => g.slots), false);
    btn("general").onclick = controls.general;
    btn("clear-order").onclick = () => controls.pick([], false);
    btn("hold").onclick = controls.hold;
    for (const id of ["march", "attack"] as const) btn(id).onclick = () => {
      controls.beforeOrder();
      this.aim(this.target === id ? undefined : id);
    };

    const types = new Map<string, number[]>();
    typeKeys.forEach((key, i) => {
      if (!types.has(key)) types.set(key, []);
      types.get(key)!.push(i);
    });
    for (const [key, slots] of types) {
      const type = info.units[slots[0]].type_name;
      const b = document.createElement("button");
      b.title = type + " · Select group, click again to cycle blocks · Shift to add";
      b.innerHTML = `<i></i><b></b><span>${esc(this.art.names[key] ?? type)}</span><em></em>`;
      paint(b.querySelector("i")!, this.art.troops[key] ?? this.art.unknown);
      b.onclick = event => controls.pick(slots, event.shiftKey);
      el("banners").append(b);
      this.groups.push({ button: b, slots });
    }
    this.show("troops");
  }

  show(page: Pane) {
    if (page !== "commands" && this.commanders.map.selected !== null) this.commanders.close();
    this.aim();
    this.page = page;
    for (const id of ["troops", "commands", "brief", "log", "help", "selection"]) el(id).hidden = page !== id;
    for (const tab of this.tabs) tab.setAttribute("aria-pressed", String(tab.dataset.pane === page || (page === "selection" && tab.dataset.pane === "troops")));
    el("side").scrollTop = 0;
  }

  aim(order?: Order) {
    this.target = order;
    for (const id of ["march", "attack"]) btn(id).setAttribute("aria-pressed", String(id === order));
    el("app").classList.toggle("aiming", !!order);
  }

  update(units: UnitTable, selected: Set<number>, general: boolean, details: SelectionDetail[], army: SideSummary, phase: string) {
    const first = details[0];
    const current = general ? "general" : details.map(u => u.name).join("|");
    if (this.lastSelection !== current) {
      this.lastSelection = current;
      if (current || this.page === "selection") this.show("troops");
    }
    const deploying = phase === "Deployment";
    const ordering = selected.size > 0 || general;
    const available = ordering
      ? general ? ["march", "clear-order"] : ["march", "attack", "hold", ...(deploying ? ["left", "right"] : ["clear-order", "muster"]), "form"]
      : deploying ? ["original", "compact", "muster", "general"] : ["muster", "general"];
    for (const b of this.actions) {
      b.hidden = b.id.startsWith("call-") ? ordering || el("signals").hidden
        : !available.includes(b.id) || (b.id === "compact" && !this.table.compact);
      b.disabled = (this.spectate || phase === "Ended") && !["clear-order", "muster"].includes(b.id);
    }
    el("actions").classList.toggle("orders", selected.size > 0);
    for (const { button, slots } of this.groups) {
      let count = 0, men = 0, start = 0;
      for (const i of slots) {
        start += this.info.units[i].start_men;
        if (units.get(i, "gone")) continue;
        count++;
        men += units.get(i, "men");
      }
      button.disabled = !count;
      const badge = button.children[1];
      if (badge.textContent !== String(count)) badge.textContent = String(count);
      button.setAttribute("aria-pressed", String(slots.some(i => selected.has(i))));
      button.style.setProperty("--fill", percent(men / start));
    }

    const total = details.reduce((n, d) => n + d.men, 0);
    const full = details.reduce((n, d) => n + d.start, 0);
    let cell = this.art.generals[this.viewer];
    let title = this.table.commanders[this.viewer];
    let rank = army.name;
    let sub = general ? "General selected" : "Commander in chief";
    let body = meter("Strength", number(army.men), army.share) +
      `<span class="details">${number(army.killed + army.wounded + army.captured)} lost · ${percent(army.share)} fighting</span>`;
    if (first?.own) {
      const group = details.length > 1;
      const shared = details.every(d => d.typeKey === first.typeKey);
      cell = shared ? this.art.troops[first.typeKey] ?? this.art.unknown : cell;
      title = group ? (shared ? this.art.names[first.typeKey] ?? first.type : "Mixed force") : first.name;
      rank = group ? details.length + " blocks" : first.order;
      sub = details.every(d => d.commander === first.commander) ? first.commander ?? "" : "Multiple commanders";
      const morale = details.reduce((n, d) => n + d.morale * d.men, 0) / Math.max(1, total);
      const moraleText = group ? percent(morale) : STATE_NAMES[first.state] ?? percent(morale);
      body = meter("Men", number(total), total / full) + meter("Morale", moraleText, morale, "spirit");
      const form = details.every(d => d.formation === first.formation) ? first.formation : "Mixed formations";
      const extra = shared ? " · " + percent(first.armor) + " armour" : "";
      body += `<span class="details">${esc(form ?? "")}${extra}</span>`;
      if (!group && first.order.startsWith("Attacking")) rank = "Attacking";
      if (!group && first.courier) rank = "ETA " + first.courier;
      if (!group && first.melee) rank = "In melee";
    } else if (first?.intel) {
      const i = first.intel;
      cell = i.sure ? this.art.troops[first.typeKey] ?? this.art.unknown : this.art.unknown;
      title = i.sure ? first.type : "Unknown troops";
      rank = "Enemy";
      sub = i.lost ? "Contact lost" : i.inSight ? "In sight" : "Last reported";
      const estimate = (n: number) => number(50 * Math.round(n / 50));
      const men = i.high - i.low < 50 ? "About " + estimate(first.men) : estimate(i.low) + "–" + estimate(i.high);
      body = `<strong>${men} men</strong><span class="details">${STATE_NAMES[first.state] ?? ""} · ${esc(first.terrain)}</span>`;
    }
    const card = `<strong>${esc(title)}</strong><small>${esc(sub)}</small>${body}`;
    if (card !== this.lastCard) {
      this.lastCard = card;
      this.readout.innerHTML = card;
    }
    paint(this.portrait.querySelector("i")!, cell);
    const ribbon = this.portrait.querySelector("em")!;
    if (ribbon.textContent !== rank) ribbon.textContent = rank;
    const latest = el("log-list").firstElementChild?.lastChild?.textContent;
    const prompt = this.target === "march" ? "Choose a destination · Esc to cancel" : this.target === "attack" ? "Choose an enemy · Esc to cancel"
      : this.page === "selection" ? "Click Army to return to orders"
      : this.page === "commands" ? el(this.commanders.map.selected === null ? "command-news" : "report").textContent
      : this.page !== "troops" ? ""
      : details.length === 1 && first?.pressure ? first.pressure
      : selected.size ? (deploying ? "Right-drag to deploy · Right-click to order" : "Right-drag a line · Right-click to order")
      : deploying ? (ordering ? "Right-click to give opening orders" : "Select troops or draw a plan") : latest;
    if (this.dispatch.textContent !== prompt) this.dispatch.title = this.dispatch.textContent = prompt ?? "";
  }
}
