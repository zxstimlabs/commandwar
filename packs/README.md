# War Packs

Everything a battle is made of, from the rules of an era to the map of one
afternoon's fighting, lives in War Packs. A pack can be an era, a battle or
anything else, and it can build on other packs. The engines contain no era: they
read what the packs give them.

| Pack | What it is |
| --- | --- |
| `roman` | The Roman Republic: weapons, unit types, terrain and rules |
| `the_brook` | A battle, built on `roman` |
| [`zama`](zama/README.md) | Scipio Africanus against Hannibal, with two illustrated war tables |
| `napoleonic` | A Napoleonic test era that keeps the engines era-neutral |
| `the_ridge` | A test battle, built on `napoleonic` |

## Making a pack

A pack is a folder with a manifest, `pack.ron`, and the content files it lists:

```ron
(
    id: "the_brook",            // must match the folder name
    name: "The Brook",
    version: "0.1.0",
    description: "A legion against a Gallic host across a brook valley.",
    authors: ["Your name"],
    license: "CC-BY-SA-4.0",
    depends: ["roman"],         // packs this one builds on, loaded first
    files: ["battle.ron"],      // content files, merged in this order
    experimental: false,        // true while it is unbalanced or unfinished
    // hooks: "hooks.wasm",     // the pack's own code, if any: see Hooks below
)
```

Each content file is a RON struct whose fields are **sections**:

| Section | Read by | What it holds |
| --- | --- | --- |
| `rules` | WarComputer | Every number the rules use: combat, morale, movement, command, outcome |
| `weapons` | WarSim, WarComputer | Weapons by key: rate of fire, lethality by range, ammunition |
| `blocks` | WarSim | Block types by key: tags, men, speed, weapon, melee, morale, size |
| `terrain` | WarSim | Ground by key: name, speed, cover, sight blocked, concealment, how much each ground cover slows it |
| `formations` | WarSim | Formations by key: width, depth, speed, density, all-round, time to form, tags |
| `modifiers` | WarComputer | Era rules as data: conditions, and what they multiply |
| `reactions` | WarComputer, WarSim | Era rules as data that react to routs, charges, losses and the weather |
| `links` | WarComputer | How orders travel: messengers, flags, wires, radio |
| `signals` | WarSim | Calls every commander within reach hears at once: trumpets, flares, a radio net |
| `weather` | WarSim, WarComputer | Kinds of weather by key, built from primitives: sight, what builds up on the ground, fatigue, recovery, interference, tags |
| `ground` | WarSim, WarComputer | Ground covers by key, such as mud and snow: how fast they fade, how much they slow messengers |
| `scenarios` | WarSim | Battles by id: map, sides, armies, weather |
| `art` | Front-ends only | How the battle is presented, such as `menu_map: "papyrus"` |

`modifiers` add rules without code. Each one has conditions (`when`) and multiplies
`lethality`, `power` (melee and pursuit), `impact` (charges), `shock` or `speed`:

```ron
modifiers: {
    "horse_against_square": (when: (attacker: "mounted", target_formation: "square", attack: Melee), power: 0.4),
    "rain_on_powder": (when: (attack: Fire, conditions: "wet"), lethality: 0.5),
    "charging_in_mud": (when: (attack: Charge, ground: { "mud": 0.5 }), impact: 0.6),
}
```

Conditions can test the attack (`Fire`, `Melee`, `Charge`, `Pursuit`), the
attacker's and target's tags, formations, terrain and morale states, the weapon,
the aspect, the range, surprise, the battle's `conditions` (the weather now, its
tags, and any the scenario names), and what lies on the ground (`ground` at
least so thick, `ground_below` thinner). A list holds when any of its entries
does. Names that exist nowhere in the packs are errors, so typos are caught when
the battle loads.

`weather` kinds are built from primitives, so a pack can have rain, a heat wave,
snow, a storm or a dust storm without engine code: `sight` (×) and
`sight_limit` (metres), `builds` (how much of each ground cover builds up an
hour; negative clears it), `fatigue` and `recovery` (×), `interference` (0..1, on
instant links) and `tags`. `ground` covers such as mud and snow lie 0..1 thick,
fade by `fades_per_hour`, and slow messengers by `courier`; each terrain kind's
`slows` says how much they slow blocks there. A scenario sets the weather:

```ron
weather: (
    start: "fog",
    ground: { "mud": 0.7 },
    changes: [(after: 60, to: "clear"), (after: 180, within: 60, to: "rain", chance: 0.4)],
),
```

Changes come `after` so many minutes; `within` spreads one over a window and
`chance` may cancel it, both decided by the seed. The full palettes are in
`napoleonic/weather.ron` and `roman/weather.ron`.

`reactions` change blocks, once, when something happens: a block starts to rout
(`Routs`), charges home (`Charges`), is lost (`Lost`), or the weather turns
(`WeatherTurns`). `subject`, `target` (a charge's) and `weather` (a key or tag)
narrow what it reacts to. Each effect goes `to` the `Subject`, the `Target`, the
subject's `Friends` or `Enemies`, or all `Blocks`, narrowed by `tags` and by
`within` metres of the subject, and adds to `morale`, `disorder` or `fatigue`:

```ron
reactions: {
    "the_guard_recoils": (on: Routs, subject: "guard", effects: [(to: Friends, within: 3000, morale: -0.25)]),
    "blown_horses": (on: Charges, subject: "mounted", effects: [(to: Subject, fatigue: 0.3)]),
    "soaked": (on: WeatherTurns, weather: "wet", effects: [(to: Blocks, fatigue: 0.1)]),
}
```

Reactions fire after everything else in the second that set them off, and what
they do sets off nothing more until the next second.

## Hooks

Rules that data can't express go in code: a WebAssembly module the pack names
in its manifest, `hooks: "hooks.wasm"`. The engine calls `on_event` for each
event reactions see and `on_minute` once a minute. The hook reads the battle
through calls from module `cw` and gives effects, as a reaction does. The list
of calls and the rules (no floating point, a budget of work per call, 16 numbers
kept between calls) are in `engines/warsim/src/hooks.rs` and the spec, section
5.5. A hook that fails is switched off for the rest of the battle, with a
`HookStopped` event saying why; `cw-cli --check` reports a module that can't
load.

Any language that compiles to WebAssembly without floating point will do. In
Rust, elephants that break trample their own side (slot 0 counts how often):

```rust
#![no_std]

#[link(wasm_import_module = "cw")]
unsafe extern "C" {
    fn blocks() -> i32;
    fn side(b: i32) -> i32;
    fn state(b: i32) -> i32;
    fn distance(a: i32, b: i32) -> i64;
    fn tagged(b: i32, tag: *const u8, len: i32) -> i32;
    fn add_disorder(b: i32, v: i64);
    fn add_morale(b: i32, v: i64);
    fn get(slot: i32) -> i64;
    fn set(slot: i32, v: i64);
}

const ONE: i64 = 1 << 32;
const ROUTS: i32 = 0;
const LOST: i32 = 4;

fn has(b: i32, tag: &str) -> bool {
    unsafe { tagged(b, tag.as_ptr(), tag.len() as i32) == 1 }
}

#[unsafe(no_mangle)]
pub extern "C" fn on_event(event: i32, subject: i32, _target: i32) {
    if event != ROUTS || !has(subject, "elephant") {
        return;
    }
    unsafe {
        set(0, get(0) + 1);
        for b in 0..blocks() {
            if b != subject && side(b) == side(subject) && state(b) != LOST && distance(b, subject) <= 150 * ONE {
                add_disorder(b, ONE / 2);
                add_morale(b, -ONE / 10);
            }
        }
    }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}
```

Build it as a `cdylib` with `panic = "abort"` in the release profile, with
`cargo build --release --target wasm32-unknown-unknown`, and copy the `.wasm`
into the pack. This one is about 1 KB.

`links` are the ways orders travel. A messenger has a `speed` and a `base_delay`
and can be taken on the road (`capture_risk`, near enemy blocks); an `instant`
link (flags, a telegraph, radio) waits out its `base_delay` alone, can need a
`range` and `needs_line_of_sight`, and can be jammed by enemy blocks with a
`jammer`, resisted by `jam_resist`. Each block type lists the `links` that reach
it in order of preference, and the next is tried when one fails. A pack with no
links has one: a courier.

```ron
links: {
    "aide":  (name: "Aide-de-camp", speed: 6, base_delay: 20, capture_risk: 0.2),
    "flags": (name: "Flags", instant: true, base_delay: 5, range: 1500, needs_line_of_sight: true),
}
```

Each side sees the enemy only as contacts: judged positions with an area of
uncertainty, strengths as a range and types as guesses, all sharper the closer
and more skilled the observer. Block types set their `scouting` skill (0..1;
light cavalry judge well, line infantry badly) and `rules.intel` sets how far
observers misjudge, how fast an unconfirmed sighting's uncertainty grows and when
it becomes a lost contact.

`rules.intel.resolve` sets how clear a sighting must be to tell one block from
its neighbours: the share of its sight an observer stands at, eased by skill.
Within it, or while fighting a block, firing at it or under its fire, a block is
a contact of its own, which can be attacked. Beyond it, blocks within
`group_gap` metres of each other are one group: an area, a strength, the type
most of it is taken for and a count of blocks that is always a range, as in
"2 to 4 blocks". A group can't be attacked until someone comes close enough to
tell its blocks apart; WarBrain is held to the same rule. The default, 1, tells
every sighting apart.

```ron
intel: (resolve: 0.3, group_gap: 300),
```

A scenario gives each side `intel`: reports from before the battle, never the
truth. Each names the enemy blocks it is about, which no player or WarBrain is
told, and says where they are thought to be, give or take `error` metres at the
start. `age` is how old it is in seconds; `by` is who it came from. `type` and
`men` are what it says they are and how many, if it says. Each report is a group
in the general's picture and his commanders' from deployment on. It ages from
the start of the battle and gives way to what is seen. Players read each side's
briefing as it was given all battle.

```ron
intel: [
    (units: ["Elephants I", "Elephants II"], pos: (x: 1800, y: 900), error: 250,
     age: 2400, by: "scouts", type: "elephants", men: (60, 120)),
    (units: ["Numidian horse"], pos: (x: 600, y: 700), error: 600, by: "a deserter"),
],
```

Your own army is in the fog too. The general sees for himself what is within his
`rules.command.general_sight`; everything else, his own blocks included, he knows
from reports. Blocks report every `rules.command.report_every` seconds, and sooner
(but not within `report_gap` of the last) when they have news: orders received,
a change of heart, a new enemy in sight. Reports travel over the block's links
like orders, and can be captured or jammed the same ways.

Scenarios can split a side into `commands`, each led by a commander who stands
on the map, sees for himself, steadies troops near him and is played by WarBrain.
Commands nest with `under`; each block names its `command`, and blocks in none
answer to the general. News climbs the chain: blocks report to their commander,
who passes it on with his own reports. The general gives a commander a directive
(hold, advance, attack, screen, hold back, wait in reserve, withdraw), which can
wait for a trigger: a time, a signal, or an enemy coming near a place. Commanders
and the general talk over `rules.command.links`. An order the general sends a
block in a command takes it under him until he hands it back.

```ron
commands: [
    (key: "left", name: "Left wing", pos: (x: 1300, y: 2550)),
    (key: "left_guns", name: "Left guns", under: "left", pos: (x: 1900, y: 2450)),
],
units: [
    (name: "1st Line", type: "line_infantry", command: "left", pos: (x: 1100, y: 2350), facing: (x: 0, y: -1)),
],
```

`signals` name calls a general can give over one of the `links`: every commander
below him within its reach hears it, and directives can wait for one.

```ron
signals: {
    "advance": (name: "Beat the advance", link: "drums"),
}
```

`rules.cohesion` turns on disorder (from marching, running, re-forming and
formations such as a column), fatigue (from marching, running and fighting;
scenarios can start troops tired) and surprise (a blow from an enemy a block's
side hadn't seen). All are off unless a pack sets them.

Every field of `rules` has a default, listed in
[engines/warcomputer/src/rules.rs](../engines/warcomputer/src/rules.rs), so a pack
lists only what its era changes. Battles can be fought with no `rules` section.

The existing packs are the best guide to the fields. Numbers are in metres,
seconds and men; morale and modifiers are fractions (0.25 = 25 %).

## Naming things

A pack names its own things; the engines know no era's words.

- **Tags** say what kind of troops a block type is: `tags: ["mounted"]`. Rules
  refer to tags, never to type names. Today's packs use `foot`, `mounted` and
  `artillery`; until doctrine comes from packs, WarBrain reads `mounted` and
  `artillery`, and the battle page picks a symbol from them.
- **Formations** are keyed by name (`"square"`). A block type lists the ones it
  knows, `formations: ["line", "column", "square"]`, and starts in the first. A
  formation's `tags` join the block's while it stands in it, so a rule or
  modifier can name `square` without naming any block type.
- **Terrain** is keyed by name (`"woods"`), with a `name` players read. A map
  lays ground by those keys, over its `base_ground` (`"open"` when left out).

## Building on another pack

Packs load after the packs they depend on, and a later pack overrides an earlier
one by key. Maps and structs merge key by key, all the way down; anything else (a
number, a list, an enum variant) is replaced whole. So a pack lists only what it
changes:

```ron
(
    blocks: {
        "veteran_cohort": (morale: 0.95),  // everything else stays as in roman
    },
    rules: (
        outcome: (army_breaks_below: 0.5),
    ),
)
```

## Checking a pack

```sh
cargo run --release -p cw-cli -- --check                    # check every pack: problems, art, one battle each
cargo run --release -p cw-cli -- --list                     # the battles the packs hold
cargo run --release -p cw-cli -- --scenario the_brook       # fight it 50 times, AI against AI
cargo run --release -p cw-cli -- --scenario the_brook --trace 7
```

Errors name the file, line and column, or the section and key.

## Licence

Packs in this folder are licensed under [CC BY-SA 4.0](LICENSE). Every pack
states its licence in its manifest.
