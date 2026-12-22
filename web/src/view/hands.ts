import type { Vec2 } from "../generated/Vec2";
import type { BattleView } from "./battle";

const smooth = (n: number) => {
  const t = Math.max(0, Math.min(1, n));
  return t * t * (3 - 2 * t);
};

// The forearm rotates about the wrist. The hand has its own wrist angle and
// a measured fingertip contact, so an angled reach doesn't move the grip.
class Arm {
  readonly node = document.createElement("div");
  private readonly hand = new Image();
  private readonly wrist: Vec2;
  private readonly tip: Vec2;
  ready = false;

  constructor(src: string, pointing: boolean) {
    this.wrist = pointing ? { x: 90, y: 162 } : { x: 102, y: 172 };
    this.tip = pointing ? { x: 112, y: 0 } : { x: 49, y: 17 };
    const { x, y } = this.wrist;
    const sleeve = new Image();
    const node = this.node;
    node.hidden = true;
    node.className = "camp-hand";
    node.setAttribute("aria-hidden", "true");
    node.style.transformOrigin = this.hand.style.transformOrigin = x + "px " + y + "px";
    sleeve.style.maskImage = `linear-gradient(transparent ${y-13}px, black ${y}px, black 89%, transparent)`;
    this.hand.style.maskImage = `linear-gradient(black ${y}px, transparent ${y+13}px)`;
    for (const img of [sleeve, this.hand]) {
      img.alt = "";
      img.fetchPriority = "low";
      img.src = src;
    }
    node.append(sleeve, this.hand);
    document.getElementById("map")!.append(node);
    void Promise.all([sleeve.decode(), this.hand.decode()]).then(() => { this.ready = true; })
      .catch(() => console.warn("Hand unavailable", src));
  }

  pose(x: number, y: number, angle: number, bend: number, size: number) {
    const hand = angle + bend;
    const dx = (this.wrist.x - this.tip.x) * size, dy = (this.wrist.y - this.tip.y) * size;
    const left = x + dx * Math.cos(hand) - dy * Math.sin(hand) - this.wrist.x;
    const top = y + dx * Math.sin(hand) + dy * Math.cos(hand) - this.wrist.y;
    this.node.style.transform = `translate3d(${left}px,${top}px,0) rotate(${angle}rad) scale(${size})`;
    this.hand.style.transform = `rotate(${bend}rad)`;
    this.node.hidden = false;
  }
}

export class CampHands {
  private readonly general: Arm;
  private readonly advisor: Arm;
  private readonly stage = document.getElementById("stage")!;
  private enabled = !matchMedia("(prefers-reduced-motion: reduce)").matches;
  private nextVisit = performance.now() + 6500;
  private leftFlank = true;
  private followUp?: { at: Vec2; when: number };
  private gesture?: { idle?: boolean; pointing: boolean; at: Vec2; start: number; release: number; side: number };

  constructor(private readonly view: BattleView, art: { general: string; advisor: string }) {
    this.general = new Arm(art.general, false);
    this.advisor = new Arm(art.advisor, true);
    const button = document.getElementById("toggle-hands")!;
    button.hidden = false;
    const update = () => {
      button.textContent = this.enabled ? "Hands on" : "Hands off";
      button.setAttribute("aria-pressed", String(this.enabled));
      if (!this.enabled) this.clear();
    };
    button.onclick = () => { this.enabled = !this.enabled; update(); };
    update();
  }

  clear() {
    this.followUp = undefined;
    this.gesture = undefined;
    this.general.node.hidden = this.advisor.node.hidden = true;
    this.stage.classList.remove("gripping");
  }

  grip(at: Vec2) {
    if (!this.enabled || !this.general.ready) return;
    if (this.gesture && !this.gesture.pointing && this.gesture.release === Infinity) {
      this.gesture.at = at;
      return;
    }
    this.clear();
    const zone = this.view.info.sides[this.view.viewer].deploy_zone;
    const side = zone.min.y + zone.max.y > this.view.info.map.height ? 1 : -1;
    this.gesture = { pointing: false, at, start: performance.now(), release: Infinity, side };
    this.stage.classList.add("gripping");
  }

  place(at: Vec2, flank?: Vec2) {
    if (!this.enabled || !this.general.ready) return;
    this.grip(at);
    if (this.gesture) this.gesture.release = performance.now() + 430;
    if (flank) this.followUp = { at: flank, when: performance.now() + 650 };
  }

  release() {
    const g = this.gesture;
    if (g && !g.pointing && !Number.isFinite(g.release)) g.release = performance.now();
    this.stage.classList.remove("gripping");
  }

  point(at: Vec2, idle = false) {
    if (!this.enabled || !this.advisor.ready) return;
    this.clear();
    const side = at.x * this.view.zoom + this.view.tx < this.view.app.screen.width / 2 ? 1 : -1;
    const start = performance.now();
    this.gesture = { idle, pointing: true, at, start, release: start + 1050, side };
  }

  interrupt() {
    this.followUp = undefined;
    const now = performance.now();
    this.nextVisit = Math.max(this.nextVisit, now + 6500);
    if (this.gesture?.idle) this.gesture.release = Math.min(this.gesture.release, now);
  }

  draw(quiet: boolean) {
    const now = performance.now();
    if (this.followUp && now >= this.followUp.when) this.point(this.followUp.at);
    if (quiet && this.enabled && this.advisor.ready && !this.gesture && now > this.nextVisit && !document.hidden) {
      const zone = this.view.info.sides[this.view.viewer].deploy_zone;
      this.point({
        x: this.leftFlank ? zone.min.x + 140 : zone.max.x - 140,
        y: zone.min.y + zone.max.y > this.view.info.map.height ? zone.min.y + 38 : zone.max.y - 38,
      }, true);
      this.leftFlank = !this.leftFlank;
      this.nextVisit = now + 19000 + Math.random() * 11000;
    }
    const g = this.gesture;
    if (!g) return;
    const { pointing, at, start, release, side } = g;
    const elapsed = Math.min(now, release) - start;
    const retreat = smooth((now - release) / (pointing ? 390 : 235));
    if (retreat === 1) return this.clear();
    const { width, height } = this.view.app.screen;
    const x = at.x * this.view.zoom + this.view.tx;
    const y = at.y * this.view.zoom + this.view.ty;
    if (x < 0 || x > width || y < 0 || y > height) return this.clear();
    const reach = smooth(elapsed / (pointing ? 430 : 155)) * (1 - retreat);
    const lift = 1 - reach;
    const base = Math.min(2.75, Math.max(.43, this.view.zoom * 2.8));
    const tap = pointing ? Math.sin(6 * reach + elapsed * .013) : 0;
    // The advisor comes in from the nearest flank. The player reaches from
    // behind their own line. Withdraw along the same arc after the drop.
    const angle = pointing ? side * (Math.PI / 2 - .1)
      : (side === 1 ? 0 : Math.PI) + .3 * (x / width - .5) - .08;
    const distance = pointing ? (side > 0 ? x : width - x) : (side > 0 ? height - y : y);
    const size = Math.min(base * 1.3, Math.max(base, distance / 334)) * (1 + lift * .08);
    const away = (pointing ? 23 + tap * 3 : 9) * size + lift * (distance + size * 100);
    const bend = lift * .22 + (pointing ? .075 * tap : -.16);
    const arm = pointing ? this.advisor : this.general;
    arm.pose(x - Math.sin(angle) * away, y + Math.cos(angle) * away, angle, bend, size);
  }
}
