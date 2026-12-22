# Design a battle using the Zama table

This example makes an independent scenario called The Foothills. It inherits
Zama's rules and art, changes the size and display name of one type of infantry,
and gives the new battle its own commander names and deployment preset.
The original Zama scenario remains playable.

## 1. Create the pack

From the repository root, create a new folder named `packs/foothills/` and
save this as `pack.ron` inside it.

```ron
(
    id: "foothills", name: "The Foothills", version: "0.1.0",
    description: "An alternate deployment on the plain.",
    authors: ["Your name"], license: "CC-BY-SA-4.0",
    depends: ["zama"], files: ["battle.ron", "changes.ron"],
)
```

## 2. Set the battlefield

Copy [battle.ron](battle.ron) into the new folder. Change the scenario key
from `"zama"` to `"foothills"` and the name to `"The Foothills"`.
Change the description to tell players what happened and what to do.
Try moving Velites I to `pos: (x: 920, y: 950)`. Positions use metres
from the top left of the map. Keep starting positions inside each side's
deployment zone.

Edit this copy's terrain, relief, time limit, sides, commands and units to
design your battle. Lists replace earlier lists in full. Keep the original
map dimensions while using the same printed map, compass and spot heights.

## 3. Tune the battle and its presentation

Save this as `changes.ron` beside the new `battle.ron`.

```ron
(
    blocks: {"hastati": (men: 2100, name: "First line")},
    art: (table: (
        compact: (label: "Tighten centre", width: 0.8),
        commanders: ["Flavius", "Hanno"],
        briefings: [
            "Keep the pass open for your cavalry.",
            "Use the hills to screen your approach.",
        ],
    )),
)
```

Maps and structs merge by key. Each of the four infantry blocks now has
2,100 men, so the First line card should show 8,400. The original group
in Zama still has 9,600. The new deployment button scales horizontal
distances from the centre of the deployment zone to 80%. It inherits
the list of tags that keep their original spacing.

## 4. Play and check

Run these commands from the repository root.

```sh
cargo run --release -p cw-cli -- --list
cargo run --release -p cw-cli -- --scenario foothills --battles 1 --seed 1
cd web
bun run dev
```

Open `/battle?scenario=foothills&side=0` on the dev server. Check both sides,
try the deployment presets and play through the opening. Run a larger set of
AI battles to investigate balance. Restart the dev server after adding a new
pack folder or asset if it hasn't appeared in the menu.

## Where changes belong

| Goal | Edit |
| --- | --- |
| Change who fights, where they start or the terrain | `scenarios` in the new battle file |
| Define a troop type, weapon, formation, command link or signal | The corresponding section in a content file, as in [blocks.ron](blocks.ron) |
| Tune an outcome such as the effect of open order on a charge | A rule or conditional modifier in the pack |
| Change the table, portraits, captions or placement presets | `art.table`, as in [art.ron](art.ron) |
| Add a capability the current rules cannot express | Propose a reusable mechanism for the appropriate engine and configure it in the pack |

The web client renders the player's reports and submits the same commands
as the other clients. A deployment preset sends ordinary deployment and
formation commands. WarSim validates them. WarComputer evaluates rules and
WarBrain makes decisions from the information available to its commanders.
Changes to portraits and captions have no combat effects.

### Art conventions

- The web client looks in your pack's `art/` directory first, then the
  `assets_from` pack. Put a replacement file with the same name in your
  own folder to override just that asset.
- `miniatures.file` names a transparent sprite sheet. In `miniatures.troops`,
  map each block type key to its crop `rect: [left, top, width, height]` in
  pixels and its standing `height` in map units. Crop tightly around the
  figure without a base. The renderer fits a round base to each figure.
  Figures appear only during preparation, on focus or at close zoom when there is room.
  Use `mirror_sides: [1]` to face the second army's
  figures the other way. Unmapped types and uncertain reports use the
  stamped emblems. These settings have no effect on combat or line of sight.
- `portraits.file` names a square atlas of four rows and four columns.
  Count cells from 0 to 15, left to right, top to bottom. Map block type
  keys to cells in `troops`. Use `names` for short captions. `generals` and
  `leaders` follow side and command order. Reserve `unknown` for contacts
  whose identity is uncertain.
- `markers.troops` maps troop keys to `box`, `wedge`, `round` or `chevron`.
  A match in `markers.forms` overrides the troop symbol by formation key.
  The default is `box`. All four fit the reported frontage and depth.
  A round symbol stretches into an oval for uneven dimensions. These
  choices only affect display and picking. Define playable formation
  changes in the block data. Optional `markers.suffixes` lists short unit
  name endings to display next to friendly emblems where space permits.
- `markers.shock_tags` lists troop tags that trigger an impact animation
  on an observed charge. Omit it for edge indicators only. Set the effect
  on morale in the combat modifiers in [blocks.ron](blocks.ron).
- `ink.guard` contains one defensive ink colour per side. `ink.advance`
  and `ink.attack` colour movement and attack orders. Use hex RGB colours.
- `vegetation` maps terrain keys to the visual treatments `trees` and
  `brush`. The terrain record defines movement and visibility.
- `camp.lamp_placement` places the lamp outside the top or bottom `edge`.
  Its centre is a fraction `x` of the map width from the left. The distance
  `offset_y` from the edge and the lamp's `width` use map units. Set
  `wick_right` for the direction and `angle` for clockwise rotation in degrees.
  Set `beside: true` to move it just left of the upper corner on wide tables.
- `signal_icons` maps signal keys to button symbols. Unmapped signals
  use the standard flag. Signal range, delay and availability come from
  the pack's links and the simulation.
- To start with a plain map and standard controls, depend on an era
  pack such as `roman` and supply a scenario using that era's block types.
  See the [War Pack reference](../README.md) for more sections.
