import sand from "./sand.jpg";
import clay from "./clay.jpg";
import paper from "./paper.jpg";
import table from "./table.jpg";
import modern from "./modern.jpg";

export type MapStyle = "papyrus" | "paper";

const eras = [
  { name: "Prehistoric Warfare", period: "Before 3000 BC", src: sand },
  { name: "Bronze Age", period: "c. 3000 – 1200 BC", src: clay },
  { name: "Medieval Warfare", period: "c. 500 – 1500", src: paper },
  { name: "Napoleonic Wars", period: "1803 – 1815", src: table },
  { name: "Modern Warfare", period: "21st century", src: modern },
];

const $ = (id: string) => document.getElementById(id)!;

/** Keep the gallery independent of the playable scenario selection. */
export function initTheatre() {
  const map = $("warmap");
  const playback = $("playback");
  const motion = matchMedia("(prefers-reduced-motion: reduce)");
  let paused = motion.matches;
  let inPanel = false;
  let index = eras.findIndex((era) => era.src === table);
  let timer = 0;
  let request = 0;

  const markers = eras.map((era, i) => {
    const button = document.createElement("button");
    button.title = era.name;
    button.setAttribute("aria-label", era.name);
    button.onclick = () => select(i);
    $("markers").append(button);
    return button;
  });

  // Leave the old image in place until the incoming image is decoded.
  async function show(src: string) {
    const id = ++request;
    const current = map.querySelector<HTMLImageElement>("img.visible")!;
    if (current.src === new URL(src, document.baseURI).href) return;
    const next = new Image();
    next.alt = "";
    next.src = src;
    try {
      await next.decode();
    } catch {
      return;
    }
    if (id !== request) return;
    next.className = "visible incoming";
    map.append(next);
    current.classList.remove("visible");
    window.setTimeout(() => current.remove(), 1500);
  }

  function schedule() {
    clearTimeout(timer);
    const running = !paused && !inPanel && !document.hidden;
    map.classList.toggle("running", running);
    playback.classList.toggle("paused", paused);
    playback.title = paused ? "Resume map rotation" : "Pause map rotation";
    playback.setAttribute("aria-label", playback.title);
    if (running) timer = window.setTimeout(() => select(index + 1), 12000);
  }

  function select(i: number) {
    index = (i + eras.length) % eras.length;
    const era = eras[index];
    $("period").textContent = era.period;
    $("era").textContent = era.name;
    markers.forEach((marker, i) => marker.setAttribute("aria-pressed", String(i === index)));
    void show(era.src);
    schedule();
  }

  $("prev").onclick = () => select(index - 1);
  $("next").onclick = () => select(index + 1);
  playback.onclick = () => {
    paused = !paused;
    schedule();
  };
  motion.onchange = () => {
    paused = motion.matches;
    schedule();
  };
  document.addEventListener("visibilitychange", schedule);
  select(index);

  return (open: boolean, style?: MapStyle) => {
    inPanel = open;
    void show(style ? (style === "paper" ? table : paper) : eras[index].src);
    schedule();
  };
}
