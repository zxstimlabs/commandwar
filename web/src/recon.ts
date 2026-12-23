import type { CouncilReport } from "./battles";
import type { BriefingInfo } from "./generated/BriefingInfo";
import type { Estimate, Frame, FromWorker } from "./protocol";
import { fieldIndex } from "./protocol";

type Ready = Extract<FromWorker, { type: "ready" }>;

export function elapsed(seconds: number) {
  const s = Math.floor(seconds);
  return s >= 60 ? Math.floor(s / 60) + "m" + (s % 60 ? " " + s % 60 + "s" : "") : s + "s";
}

export function provenance(src: number, age: number, arrived: number, by = "War council") {
  if (src === 2) return by + " · " + elapsed(age) + " ago";
  const seen = age ? "Seen " + elapsed(age) + " ago" : "Just seen";
  if (src === 0) return "General · " + seen;
  return "Field report · " + seen + " · " + elapsed(Math.max(0, age - arrived)) + " in transit";
}

/** The painting supplies the proportions, the engine supplies the centre and
 * uncertainty. The worker has already oriented the briefing for this viewer. */
export function reportArea(b: BriefingInfo, entry?: CouncilReport) {
  const sketch = entry?.area;
  const scale = Math.max(60, b.error) / (sketch ? Math.max(1, sketch.rx, sketch.ry) : 1);
  return { x: b.x, y: b.y, rx: (sketch?.rx ?? 1) * scale, ry: (sketch?.ry ?? 1) * scale };
}

/** WarSim owns resolution, membership, aging and identity. Only individual
 * contacts go into the formation renderer, picking and attack controls. */
export function reconnaissance(ready: Ready, viewer: number) {
  const art = ready.def.art?.table;
  const fog = art?.fog;
  if (!fog) return;
  const { info, contactFields, unitFields, courierFields } = ready;
  const enemy = info.sides.find(s => s.id !== viewer);
  const reports = art.council?.reports[viewer] ?? [];
  const tag = (type: number) => info.types[type]?.tags.find(k => Object.hasOwn(fog.labels, k)) ?? "";
  const opening: Estimate[] = info.briefing.map((b, index) => {
    const report = reports.findIndex(r => r.intel === index);
    return { ...reportArea(b, reports[report]), contact: b.contact, from: -1, source: b.by,
      age: b.age, arrived: -1, blocks: b.blocks, side: enemy?.id ?? viewer, tag: tag(b.type),
      stale: false, report: report < 0 ? undefined : report };
  });
  const c = fieldIndex(contactFields, ["id","side","type","x","y","sight","lost","age","err",
    "group","blo","bhi","src","arrived","from"] as const);
  const u = fieldIndex(unitFields, ["order","target","fire","ox","oy"] as const);
  const courier = fieldIndex(courierFields, ["order","ox","oy"] as const);
  const visible = new Set<number>();
  let hasNews = false;
  return {
    canAttack: (id: number) => visible.has(id),
    project(f: Frame) {
      visible.clear();
      if (f.phase.phase === "Ended") return;
      const { contacts: rows, engagements, units } = f;
      const stride = contactFields.length;
      // Do not reveal camp sightings simply because the player pressed Begin.
      if (fog.deployment === "briefing" && !hasNews && f.phase.phase === "Battle") {
        for (let i = 0; i < rows.length; i += stride) {
          if (rows[i+c.lost] || rows[i+c.age] < f.tick * info.tick_secs) { hasNews = true; break; }
        }
      }
      const seconds = f.tick * info.tick_secs;
      const useOpening = fog.deployment === "briefing" && !hasNews && (f.tick === 0 || rows.length > 0);
      const areas: Estimate[] = [];
      let end = 0;
      for (let i = 0; i < rows.length; i += stride) {
        if (rows[i+c.lost]) continue;
        const contact = rows[i+c.id];
        const age = rows[i+c.age];
        if (useOpening) continue;
        if (!rows[i+c.group]) {
          visible.add(contact);
          rows.copyWithin(end, i, i + stride);
          end += stride;
          continue;
        }
        const radius = Math.max(95, rows[i+c.err]);
        const by = opening.find(b => b.contact === contact)?.source;
        areas.push({ contact, x: rows[i+c.x], y: rows[i+c.y], rx: radius, ry: Math.min(215, radius * .73),
          tag: tag(rows[i+c.type]), age, side: rows[i+c.side], stale: !rows[i+c.sight] || age > fog.stale_after,
          blocks: [rows[i+c.blo], rows[i+c.bhi]], from: rows[i+c.from], arrived: rows[i+c.arrived],
          source: provenance(rows[i+c.src], age, rows[i+c.arrived], by) });
      }
      f.contacts = rows.slice(0, end);
      f.estimates = useOpening ? opening.map(b => ({ ...b, age: b.age + seconds,
        stale: seconds > fog.stale_after, source: provenance(2, b.age + seconds, -1, b.source) })) : areas;
      // The engine announces each enemy loss globally. The filtered view
      // relies on visible routs, then shows the full accounting at battle end.
      f.events = f.events.filter(e => e.type !== "UnitLost");
      f.summary = f.summary.map((s, i) => i === viewer ? s : {
        name: s.name, men: 0, start: 0, killed: 0, wounded: 0, captured: 0, share: 0,
      });
      for (let i = 0; i < f.generals.length; i += 3) {
        if (!f.generals[i+2]) f.generals[i] = f.generals[i+1] = NaN;
      }
      // Orders already in progress are still valid. Suppress their exact
      // endpoints and fire links when a previously identified target fades.
      for (let i = 0; i < units.length; i += unitFields.length) {
        if (!visible.has(units[i+u.fire])) units[i+u.fire] = -1;
        if (units[i+u.order] !== 2 || visible.has(units[i+u.target])) continue;
        units[i+u.target] = -1;
        units[i+u.ox] = units[i+u.oy] = NaN;
      }
      for (let i = 0; i < f.couriers.length; i += courierFields.length) {
        if (f.couriers[i+courier.order] === 2) f.couriers[i+courier.ox] = f.couriers[i+courier.oy] = NaN;
      }
      f.engagements = engagements.filter((_, i) => visible.has(engagements[i-i%3+1]));
    },
  };
}
