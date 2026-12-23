// Relief and ground cover for the illustrated tables. Bake a single texture
// when the field opens. Drawing coordinates below are metres in the simulation.
import type { MapInfo } from "../generated/MapInfo";
import { turnPoint } from "../orientation";
import type { Table } from "./table";
import { drawContours, hash, type Heights, terrainAt, TERRAIN_MPP } from "./terrain";

type Pen = CanvasRenderingContext2D;

export function paintField({ paper, art, northAtBottom }: Table, map: MapInfo, heights: Heights) {
  const sheet = document.createElement("canvas");
  const scale = Math.min(1, 3072 / Math.max(map.width, map.height));
  sheet.width = Math.round(map.width * scale);
  sheet.height = Math.round(map.height * scale);
  const ctx = sheet.getContext("2d")!;
  ctx.scale(scale, scale);
  ctx.drawImage(paper, 0, 0, map.width, map.height);
  ctx.save();
  // Leave the printed border intact.
  ctx.beginPath();
  ctx.rect(32, 32, map.width - 64, map.height - 64);
  ctx.clip();
  shade(ctx, map, heights);
  ctx.save();
  ctx.scale(TERRAIN_MPP, TERRAIN_MPP);
  // Odd levels avoid tracing the flat 110 m plain along grid edges.
  const lo = map.heights.reduce((a, b) => Math.min(a, b));
  const hi = map.heights.reduce((a, b) => Math.max(a, b));
  drawContours(ctx, heights, map, lo, hi, { interval: 2, offset: 1, indexInterval: 5 });
  ctx.restore();
  if (art.vegetation) vegetation(ctx, map, art.vegetation);
  ctx.font = "italic bold 30px Georgia, serif";
  ctx.fillStyle = "#502e15";
  ctx.strokeStyle = "#f4db9eba";
  ctx.lineWidth = 6;
  ctx.lineJoin = "round";
  for (const p of art.spot_heights ?? []) {
    const { x, y } = northAtBottom ? turnPoint(map, p) : p;
    const label = "• " + Math.round(heights.at(x, y));
    ctx.strokeText(label, x - 5, y + 8);
    ctx.fillText(label, x - 5, y + 8);
  }
  ctx.restore();
  if (art.camp) {
    // The engraved rose belongs to the parchment. Its needle points to
    // geographic north while labels stay upright on either side of the desk.
    const { x, y } = art.camp.compass;
    const north = northAtBottom ? 1 : -1;
    ctx.save();
    ctx.translate(x, y);
    ctx.scale(1, north);
    ctx.lineWidth = 4;
    ctx.strokeStyle = "#ffeaaf";
    ctx.fillStyle = "#8d2010";
    ctx.beginPath();
    ctx.moveTo(-12, 0);
    ctx.lineTo(0, 78);
    ctx.lineTo(12, 0);
    ctx.lineTo(0, 8);
    ctx.closePath();
    ctx.stroke();
    ctx.fill();
    ctx.scale(1, north);
    ctx.textAlign = "center";
    ctx.font = "bold 34px Georgia, serif";
    ctx.strokeText("N", 0, north * 98 + 12);
    ctx.fillText("N", 0, north * 98 + 12);
    ctx.restore();
  }
  scaleBar(ctx, 73, map.height - 68);
  folds(ctx, map.width, map.height);
  return sheet;
}

// Light catches the two sides of a fold differently. Keep this on the paper
// below the blocks, without displacing any terrain or unit coordinates.
function folds(ctx: Pen, width: number, height: number) {
  const crease = (span: number, length: number, x: number, direction: number) => {
    ctx.save();
    ctx.translate(x, 0);
    ctx.scale(direction, 1);
    const band = ctx.createLinearGradient(-span, 0, span, 0);
    band.addColorStop(0, "#ffefbb00");
    band.addColorStop(.47, "#fff1be30");
    band.addColorStop(.49, "#ffefbb75");
    band.addColorStop(.51, "#50210838");
    band.addColorStop(.56, "#50210819");
    band.addColorStop(1, "#50210800");
    ctx.fillStyle = band;
    ctx.fillRect(-span, 0, span * 2, length);
    ctx.restore();
  };
  for (const i of [1, 2, 3]) crease(80, height, width * i / 4, i === 2 ? -1 : 1);
  ctx.save();
  ctx.translate(width, 0);
  ctx.rotate(Math.PI / 2);
  crease(90, width, height / 2, 1);
  ctx.restore();
  ctx.strokeStyle = "#ffe8a58c";
  ctx.lineWidth = 4;
  ctx.strokeRect(2, 2, width - 4, height - 4);
}

// Diffuse light from the upper left. Sample across grid boundaries so that
// even a low slope reads smoothly, without drawing the simulation's cells.
function shade(ctx: Pen, map: MapInfo, heights: Heights) {
  const relief = document.createElement("canvas");
  const step = 5;
  relief.width = Math.ceil(map.width / step);
  relief.height = Math.ceil(map.height / step);
  const pen = relief.getContext("2d")!;
  const image = pen.createImageData(relief.width, relief.height);
  const d = image.data;
  for (let j = 0; j < relief.height; j++) {
    for (let i = 0; i < relief.width; i++) {
      const x = (i + .5) * step, y = (j + .5) * step;
      const dx = heights.at(x + 34, y) - heights.at(x - 34, y);
      const dy = heights.at(x, y + 34) - heights.at(x, y - 34);
      const light = (dx * .7 + dy) * (.9 + .2 * hash(i, j));
      const k = (j * relief.width + i) * 4;
      d[k] = light > 0 ? 255 : 83;
      d[k+1] = light > 0 ? 250 : 46;
      d[k+2] = light > 0 ? 195 : 21;
      d[k+3] = Math.min(126, Math.abs(light) * 20);
    }
  }
  pen.putImageData(image, 0, 0);
  ctx.drawImage(relief, 0, 0, map.width, map.height);

  // Short pen strokes follow the fall of the ground on the shaded slopes.
  ctx.strokeStyle = "#63391d65";
  ctx.lineWidth = 1.5;
  ctx.beginPath();
  for (let j = 0; j < map.height; j += 8) {
    for (let i = 0; i < map.width; i += 8) {
      const x = i + 8 * hash(i, j), y = j + 8 * hash(j, i);
      const dx = heights.at(x - 24, y) - heights.at(x + 24, y);
      const dy = heights.at(x, y - 24) - heights.at(x, y + 24);
      if (dx + dy < 1.5 + 3 * hash(i + 11, j)) continue;
      ctx.moveTo(x, y);
      ctx.lineTo(x + dx * 4, y + dy * 4);
    }
  }
  ctx.stroke();
}

function vegetation(ctx: Pen, map: MapInfo, styles: NonNullable<Table["art"]["vegetation"]>) {
  // Jitter the edges within half a tree crown. Clusters follow the actual
  // cover cells, so changing a pack's groves also changes the illustration.
  const trees: { x: number; y: number; r: number; scrub: boolean }[] = [];
  for (let j = 0; j < map.height; j += 18) {
    for (let i = 0; i < map.width; i += 18) {
      const x = i + hash(i, j) * 20;
      const y = j + hash(j, i) * 20;
      const style = styles[terrainAt(map, x, y)];
      const scrub = style === "brush";
      if (style !== "trees" && !scrub) continue;
      if (hash(i + 3, j) < (scrub ? .65 : .18)) continue;
      const r = (scrub ? 7 : 14) * (.55 + .85 * hash(j + 5, i));
      trees.push({ x, y, r, scrub });
      const wash = ctx.createRadialGradient(x, y, 0, x, y, 40);
      wash.addColorStop(0, scrub ? "#79712464" : "#55532175");
      wash.addColorStop(1, "#59551b00");
      ctx.fillStyle = wash;
      ctx.fillRect(x - 40, y - 40, 80, 80);
    }
  }
  for (const { x, y, r, scrub } of trees) {
    ctx.save();
    ctx.translate(x, y);
    ctx.scale(r, r);
    ctx.fillStyle = "#40230c66";
    ctx.beginPath();
    ctx.ellipse(.48, .5, 1.3, .76, .46, 0, Math.PI * 2);
    ctx.fill();
    const grad = ctx.createRadialGradient(-.45, -.55, .1, 0, 0, 1.1);
    grad.addColorStop(0, scrub ? "#dbbe63" : "#b5b265");
    grad.addColorStop(.55, scrub ? "#a08a37" : hash(x, y) < .5 ? "#545f34" : "#85833c");
    grad.addColorStop(1, scrub ? "#725126" : "#343920");
    ctx.fillStyle = grad;
    ctx.strokeStyle = "#4b361ac0";
    ctx.lineWidth = .1;
    ctx.beginPath();
    ctx.arc(0, 0, .74, 0, Math.PI * 2);
    for (let k = 0; k < 8; k++) {
      const a = k * Math.PI / 4;
      const size = .54 + .23 * hash(Math.round(x) + k, Math.round(y));
      const dx = size * Math.cos(a), dy = size * Math.sin(a);
      ctx.moveTo(dx + .45, dy);
      ctx.arc(dx, dy, .45, 0, Math.PI * 2);
    }
    ctx.stroke();
    ctx.fill();
    for (let k = 0; k < 14; k++) {
      const a = k * 2.4, d = .86 * Math.sqrt(k / 14);
      ctx.fillStyle = k % 3 ? "#fff4ac47" : "#231e1380";
      ctx.beginPath();
      ctx.arc(d * Math.cos(a), d * Math.sin(a), .07 + .16 * hash(x + k, y), 0, 2 * Math.PI);
      ctx.fill();
    }
    ctx.restore();
  }
}

function scaleBar(ctx: Pen, x: number, y: number) {
  ctx.save();
  ctx.translate(x, y);
  ctx.strokeStyle = ctx.fillStyle = "#4a2b13";
  ctx.font = "italic 28px Georgia, serif";
  ctx.lineWidth = 2;
  ctx.fillText("0", -6, -11);
  ctx.fillText("250 m", 196, -11);
  ctx.fillText("Contours every 2 m", 315, 6);
  ctx.strokeRect(0, 0, 250, 8);
  for (let i = 0; i < 250; i += 100) ctx.fillRect(i, 0, 50, 8);
  ctx.restore();
}
