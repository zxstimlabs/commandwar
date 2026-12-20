const assets = import.meta.glob<string>("../../../brandkit/*/*.svg", {
  eager: true,
  import: "default",
  query: "?url&no-inline",
});

const variants = [
  ["black", "Black background"],
  ["white", "White background"],
  ["transparent-dark", "Dark on transparent"],
  ["transparent-light", "Light on transparent"],
  ["transparent-gold", "Gold on transparent"],
];

const gallery = document.querySelector("#logos")!;
for (const layout of ["map", "stacked", "horizontal", "wordmark"]) {
  const section = document.createElement("section");
  const heading = document.createElement("h2");
  heading.textContent = layout === "map" ? "Map icon" : layout;
  section.append(heading);

  for (const [variant, label] of variants) {
    const file = `${layout}-${variant}.svg`;
    const url = assets[`../../../brandkit/${layout}/${file}`];
    if (!url) continue; // The standalone map has no gold lettering.
    const link = document.createElement("a");
    link.className = variant;
    link.href = url;
    link.download = file;
    link.setAttribute("aria-label", `Download ${heading.textContent}, ${label}, SVG`);
    const image = new Image();
    image.src = url;
    image.alt = "";
    const caption = document.createElement("span");
    caption.textContent = label;
    const arrow = document.createElement("b");
    arrow.textContent = "↓";
    caption.append(arrow);
    link.append(image, caption);
    section.append(link);
  }
  gallery.append(section);
}
