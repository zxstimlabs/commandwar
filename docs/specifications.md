# CommandWar specifications

**Status:** draft, agreed in outline on 20 December 2026. Section 12 lists what is
still open.

This document describes the game CommandWar is being built into: the engines,
the War Packs that feed them and the front-ends that show them. Today's code
does not match all of it yet. Section 11 says where the code stands and the order
in which it gets there.

## 1. Goals

- Real-time battles across the eras of history, played as the general. The game
  is about strategy, command and information, not graphics.
- The engines are a foundation that others tune and build on. Anyone can make an
  era, a battle or anything else as a **War Pack**, without touching engine code.
- One set of mechanisms covers every era. A mounted messenger and a radio are the
  same mechanism with different numbers: the messenger is slow and can be caught;
  the radio is instant and can be jammed.
- The same battle plays out identically on every platform: the browser today, a
  desktop game built on an engine such as Unity or Unreal later. Replays and
  multiplayer depend on this.

## 2. Principles

1. **Mechanisms live in code; numbers, names and art live in War Packs.** No
   engine code names an era, a nation, a unit type or a weapon.
2. **If a War Pack can't express something, WarComputer's vocabulary grows.** An
   era never gets a special case in engine code.
3. **The truth stays inside WarSim.** Players and the AI see only their own side's
   picture, built from what their troops observe and report.
4. **Players and the AI are equal.** They have the same commands, the same delays
   and the same kind of information.
5. **Determinism.** Code that affects the outcome uses fixed-point maths, takes
   randomness only from the seeded generator, and never iterates over hash maps
   or hash sets (see `CONTRIBUTING.md`).
6. **The engines do no rendering and no I/O.** They read no files, clocks or
   network. Hosts load War Packs and pass the content in.

## 3. Glossary

| Term | Meaning |
| --- | --- |
| **Block** | The smallest body of troops WarSim simulates: a company, a cohort, a regiment, whatever the War Pack chooses. Called `Unit` in today's code. |
| **Command** | A group of blocks under one commander: a wing, a corps, a reserve. Commands can nest. In code a commander and his command are a `Leader`, since `Command` names what a player sends. |
| **Commander** | Leads a command. On the player's side, every commander except the player is played by WarBrain. |
| **General** | The commander-in-chief of a side: the player, or WarBrain for an AI side. |
| **Order** | An instruction to a block: hold, move, attack, guard, change formation. |
| **Directive** | An instruction to a commander: hold this ridge, take that farm, wait in reserve. |
| **Link** | A way of carrying orders, directives and reports: runner, courier, flags, telegraph, radio. |
| **Report** | What a block or commander tells its superior about itself and what it sees. Reports travel over links. |
| **Picture** | Everything one side knows, built from reports and direct observation. Never the truth. |
| **Tick** | One second of battle time. |
| **Reaction** | A rule a War Pack writes as data that reacts to something happening in the battle, such as a block routing. |
| **Hook** | Code a War Pack carries for rules that data can't express. It runs sandboxed and deterministic. |
| **War Pack** | A folder of content: rules, block types, maps, scenarios, art. |

## 4. Architecture

```
Swappable:      web front-end (today) · Unity, Unreal or similar (later)
                    ▲ picture, events           │ commands
Never swapped:  WarSim (the battle) · WarComputer (the rules) · WarBrain (the commanders)
                    ▲ content
Content:        War Packs: rules, block types, maps, scenarios for the engines; art for front-ends
```

| Part | Role | Maintained by |
| --- | --- | --- |
| **WarComputer** | The rules: turns a situation into an outcome, and predicts outcomes | Core maintainer |
| **WarSim** | The battle: holds the true state, runs the clock, applies the rules | Core |
| **WarBrain** | The commanders: the enemy general, the player's own commanders, the advisor | Core |
| **War Packs** | Eras, battles and anything else: numbers, names, maps, art | Contributors |
| **Front-ends** | Draw a side's picture and send the player's commands | Core, swappable |

The three engines are written in Rust and are never re-implemented. The browser
loads them as WebAssembly. A desktop game links them as a native library through
a C interface. The front-end draws, animates and plays sounds, and may use any
maths it likes for that, because nothing it does changes the outcome.

### Repository layout

```
engines/warcomputer   WarComputer (crate warcomputer)
engines/warsim        WarSim (crate warsim; today crates/sim, crate cw-sim)
engines/warbrain      WarBrain (crate warbrain)
crates/math           cw-math: fixed-point numbers, vectors, the seeded generator
crates/pack           cw-pack: finds, layers and merges War Packs
crates/game           cw-game: runs a battle with its commanders, records the command log
crates/wasm           the browser binding
crates/cli            headless battles, balance runs and War Pack checks
packs/                War Packs (today data/)
web/                  the browser front-end
```

```
cw-math ← warcomputer ← warsim ← warbrain ← cw-game ← wasm, cli, desktop binding
cw-pack (serde and ron only) ← cw-game and hosts
```

`cw-pack` knows nothing about any engine's content. It resolves a pack and its
dependencies and merges their files into sections. Each engine then reads,
compiles and validates the sections it owns. Engines stay free of file access,
and the pack loader doesn't depend on any engine.

## 5. WarComputer: the rules

WarComputer turns a situation into an outcome. It holds no state. The caller
describes the situation in plain input structs (distances, height difference,
cover, formation, tags), and passes its random generator in when the outcome is
random. Every random rule has a twin that returns the expected outcome with no
randomness, so WarBrain predicts with exactly the rules that will decide.

WarComputer must be flexible enough that War Pack authors rarely need it
changed. It achieves that with a fixed set of mechanisms, an open vocabulary
defined by War Packs, and three layers of rules a pack can add, from the
simplest up (section 5.5).

### 5.1 Rule areas

| Area | Rules |
| --- | --- |
| Combat | Fire, melee, charges, pursuit; casualties split into killed, wounded and captured |
| Morale | Shock from losses, charges and routs nearby; recovery; morale states; rallying |
| Cohesion | Disorder, fatigue and surprise |
| Movement | Speed over terrain and slope; time to change formation and to deploy |
| Command and information | Carrying messages over links; observation accuracy; estimate error; how reports age |
| Weather | How far one sees; how the ground soaks and dries; how wet ground slows troops and messengers |
| Outcome | When an army breaks; how victory conditions are scored |

### 5.2 Open vocabulary

Everything an era names comes from War Packs:

- **Tags and capabilities** on block types, in place of fixed classes: `mounted`,
  `foot`, `armoured`, `missile`, `indirect_fire`, `jammer`, `pursues`, `scouts`.
  Rules, modifiers and doctrine refer to tags, never to type names.
- **Terrain kinds**, each with movement cost, cover, sight obstruction and
  concealment.
- **Formations**, each changing frontage, depth, speed, density, which sides count
  as flanks, and the tags the block carries while in it (a square has no flank).
- **Damage categories** such as soft, hard and air, so a weapon can be deadly to
  one kind of target and useless against another. A block is made of elements
  (men, guns, vehicles), each with a crew.
- **Morale states**: WarSim knows four behaviours (steady, shaken, wavering,
  routing). War Packs set the thresholds between them and how well a block fights
  in each.
- **Links** and **observers** (section 7).
- **Weather kinds** and **ground covers**, built from a few primitives: how far
  one sees, what builds up on the ground and what it slows, how troops tire and
  recover, interference on signals, and tags (section 5.4).
- Every constant the rules use, with today's value as the default.

### 5.3 Modifiers

Modifiers let a War Pack add era rules without code. Each one has conditions and
effects:

```ron
modifiers: {
    // Cavalry can't break a formed square, and guns tear into one.
    "horse_against_square": (when: (attacker: "mounted", target_formation: "square", attack: Melee),
                             power: 0.4, impact: 0.2),
    "guns_against_square": (when: (weapon: "cannon", target_formation: "square"), lethality: 2.0),
    // Shields locked overhead.
    "testudo": (when: (target_formation: "testudo", attack: Fire), lethality: 0.3),
}
```

- **Conditions** can test the attacker's and target's tags, formations and morale
  states, the kind of attack (fire, melee, charge, pursuit), the weapon, the
  aspect (front, flank, rear), the terrain under either side, range, whether the
  target was surprised, the battle's conditions (the weather now and its tags,
  and any the scenario names) and what lies on the ground (`ground`,
  `ground_below`).
- **Effects** multiply named quantities: lethality, melee power, charge impact,
  morale shock, speed, sight, concealment, and others as rules need them.
- Modifiers are keyed by name, so a later pack can change or neutralise one.
- Every matching modifier applies, in key order, so results are identical
  everywhere.

### 5.4 Weather

WarSim knows no particular weather. A War Pack builds each kind its era knows
from a few primitives, so rain, a heat wave, snow, a storm or a dust storm are
all data. A pack also names what builds up on the ground in some weather
(ground covers, such as mud and snow) and how much each slows every kind of
terrain. A scenario says what the weather is when the battle starts, what lies
on the ground, and how the weather may change.

```ron
ground: {
    "mud":  (name: "Mud",  fades_per_hour: 0.08, courier: 0.4),
    "snow": (name: "Snow", fades_per_hour: 0.02, courier: 0.5),
}
weather: {
    "clear":     (name: "Clear"),
    "rain":      (name: "Rain", sight: 0.6, builds: { "mud": 0.4 }, fatigue: 1.1, tags: ["wet"]),
    "storm":     (name: "Thunderstorm", sight: 0.35, builds: { "mud": 0.9 }, fatigue: 1.3, recovery: 0.8,
                  interference: 0.3, tags: ["wet", "wind"]),
    "fog":       (name: "Fog", sight_limit: 150, tags: ["murk"]),
    "blizzard":  (name: "Blizzard", sight_limit: 100, builds: { "snow": 0.8 }, fatigue: 1.8, recovery: 0.5,
                  tags: ["cold", "wind"]),
    "heat_wave": (name: "Heat wave", builds: { "mud": -0.3 }, fatigue: 1.7, recovery: 0.6, tags: ["hot"]),
}
terrain: {
    "open": (name: "Open ground", move_mult: 1.0, slows: { "mud": 0.5, "snow": 0.5 }),
    "road": (name: "Road", move_mult: 1.2, slows: { "mud": 0.1, "snow": 0.3 }),
}

// In a scenario:
weather: (
    start: "fog",
    ground: { "mud": 0.7 },  // the night's rain
    changes: [
        (after: 60, to: "clear"),                           // the fog lifts an hour in
        (after: 180, within: 60, to: "rain", chance: 0.4),  // perhaps rain in the afternoon
    ],
),
```

The primitives of a weather kind:

| Primitive | What it does |
| --- | --- |
| `sight` | Multiplies every sight range: blocks', commanders' and the general's |
| `sight_limit` | No one sees farther, in metres. Links that need line of sight (flags, lamps) reach no farther either |
| `builds` | How much of each ground cover builds up each hour it lasts. Negative clears it: a heat wave bakes the mud, a frost freezes it hard |
| `fatigue` | Troops marching, running or fighting tire this many times as fast |
| `recovery` | Troops resting recover this many times as fast |
| `interference` | 0..1: interference on instant links (radio in a thunderstorm), as enemy jamming would |
| `tags` | Words modifiers and reactions test: `wet`, `cold`, `wind`, `hot` |

- **Ground covers** lie 0..1 thick. Each fades by `fades_per_hour` whatever the
  weather (mud dries, snow melts), and builds up as the weather says.
- **Slowing.** A terrain kind's `slows` says how much of a block's speed each
  cover takes away there where it lies thickest: little on a road, much in a
  ploughed field. Marches, charges and routs slow alike. A cover's `courier`
  does the same for messengers.
- **Changes** happen `after` so many minutes of battle. One with a `chance` may
  not happen at all; one with `within` comes at some time inside that many
  minutes. The seed decides both when the battle loads, so a replay has the same
  weather. Players see the weather when it comes, not what is still to come; a
  briefing may say what is likely.
- **Modifiers.** The weather's key and tags join the battle's conditions, and
  `ground` and `ground_below` test what lies on the ground, so a pack can write
  rain on powder, cavalry floundering in mud, or round shot burying itself in
  soft ground:

  ```ron
  "rain_on_powder": (when: (attack: Fire, weapon: ["musket", "rifle"], conditions: "wet"), lethality: 0.6),
  "round_shot_in_mud": (when: (weapon: "cannon", ground: { "mud": 0.5 }), lethality: 0.6),
  "charging_in_snow": (when: (attack: Charge, ground: { "snow": 0.4 }), impact: 0.7),
  ```

- Hosts read the weather now: its kind and what lies on the ground. A
  `WeatherChanged` event tells every side when it turns.
- Not yet: daylight and the time of day, wind direction, smoke, and weather that
  differs across the field.

### 5.5 Rules a War Pack adds

A pack adds rules in three layers. Each reaches further than the one below, and
costs more to write, to check and for WarBrain to understand. A rule belongs in
the lowest layer that can express it.

1. **Data:** numbers and the open vocabulary (section 5.2).
2. **Modifiers and reactions:** rules written as data. WarBrain and the advisor
   can read them, so they can play to them and explain them.
3. **Hooks:** code, for what data can't express.

The first sets of reaction events and hook points are kept small on purpose.
More come as pack authors show what they need.

#### Reactions

Modifiers change a calculation while their conditions hold. A reaction reacts,
once, to something that happens:

```ron
reactions: {
    // "La Garde recule!": the Guard falling back shakes the whole army.
    "the_guard_recoils": (on: Routs, subject: "guard",
                          effects: [(to: Friends, within: 3000, morale: -0.25)]),
    // Elephants that break trample their own side.
    "elephants_trample": (on: Routs, subject: "elephant",
                          effects: [(to: Friends, within: 150, disorder: 0.5, morale: -0.1)]),
    // Rain on the march: wet clothes and heavy feet.
    "soaked": (on: WeatherTurns, weather: "wet", effects: [(to: Blocks, fatigue: 0.1)]),
}
```

- **Events** in the first set: a block starts to rout (`Routs`), a block charges
  home (`Charges`), a block is lost to the battle (`Lost`), and the weather
  changes (`WeatherTurns`).
- **Conditions:** the tags of the block it happened to (`subject`) and, for a
  charge, of the block charged (`target`); for the weather, the new kind's key or
  one of its tags (`weather`).
- **Effects** go to the `Subject`, the charge's `Target`, the subject's
  `Friends` or `Enemies`, or all `Blocks`, narrowed by `tags` and by distance
  from the subject (`within`, centre to centre). Each adds to a block's
  `morale`, `disorder` or `fatigue`, each held within 0..1; morale never rises
  past the most the block can have.
- Reactions fire in key order, after everything else in the tick that caused
  them, and their effects never set off further reactions in the same tick.
- Keyed by name, so a later pack can change or remove one, as with modifiers.

#### Hooks

A pack may carry a WebAssembly module for rules beyond data, named in its
manifest (`hooks: "hooks.wasm"`). The engine runs it in an interpreter compiled
into WarSim (wasmi), so the web, the desktop build and any other front-end run
it identically. The full list of calls is in `engines/warsim/src/hooks.rs`; a
worked example is in `packs/README.md`.

- **Hook points** in the first set: `on_event(event, subject, target)` for each
  of the reactions' events (0 routs, 1 charges, 2 lost, 3 weather turns), and
  `on_minute(minute)` once a minute of battle time.
- **What a hook sees:** a read-only view of the battle through calls the engine
  provides: the time, and each block's side, state, men, position, distance to
  another, morale, disorder, fatigue and tags; the weather and the ground.
- **What a hook does:** it gives effects in the reactions' vocabulary
  (`add_morale`, `add_disorder`, `add_fatigue`), applied when the call returns,
  as a reaction's would. It never changes the battle itself, so the engine
  keeps its own rules whole.
- **State:** each call starts from the module as loaded. A hook keeps only 16
  numbers of its own between calls (`get`, `set`). They are part of the battle:
  in the checksum, saves and replays.
- **Determinism:** modules that use floating point are refused when the pack
  loads; numbers go as fixed point, an `i64` with 32 bits after the point. Each
  call may do 1,000,000 units of work (about one per instruction) and use 4 MiB
  of memory. A call that runs out, traps, or asks after a block that doesn't
  exist is undone, and the hook is switched off for the rest of the battle, the
  same on every machine, with a `HookStopped` event saying why. The battle goes
  on.
- **Order:** hooks run after reactions, in pack order (dependencies first): each
  pack's events in order, then its minute.
- **Truth:** hooks see the truth, so what they decide reaches players only
  through the battle itself, never directly.
- **Packs on the web** travel as text, so a pack's module travels as base64
  (cw-pack's `encode_binary`).

## 6. WarSim: the battle

WarSim holds the whole true state of one battle and advances it one tick at a
time. It decides nothing itself: players and WarBrain decide. It calculates no
outcomes itself: it measures the situation and asks WarComputer.

### 6.1 State

- The map: heights, terrain, line of sight.
- Sides, each with its general and its tree of commands and commanders.
- Blocks: position, facing, formation, men and elements, morale, cohesion,
  fatigue, ammunition, current order. Each stands on a footprint (section 6.6).
- Messages in transit: orders, directives and reports on their links.
- Each side's picture.
- Fieldworks, the battle's conditions, pending reinforcements, objectives.
- The weather now, what lies on the ground, and the weather still to come.
- The state hooks keep.
- The phase, the tick and the random generator.

### 6.2 Contract with hosts

- **Load** a battle from compiled War Pack content and a seed.
- **Apply** a command from a side at the current tick.
- **Advance** by one tick, which returns the events of that tick.
- **Read** a side's picture, and the static facts about the battle.

The same content, seed and commands always give the same battle, bit for bit,
on every platform. A checksum of the whole state lets replays and multiplayer
peers detect any divergence.

### 6.3 Phases

| Phase | Clock | What happens |
| --- | --- | --- |
| Briefing | Stopped | Each side reads its briefing (section 8.1) |
| Preparation | Runs | Organising, deploying, scouting, resting, fortifying. No fighting yet. |
| Battle | Runs | From the first engagement to the end |
| Aftermath | Stopped | Results, and the replay of what really happened |

Preparation and battle run the same tick loop under the same rules. The only
difference is that no one has engaged yet.

### 6.4 The clock

A tick is always one second of battle time. The host chooses how many ticks to
run per real second: pause, slow, real time or fast-forward, in every phase.
The speed never changes the outcome.

### 6.5 One tick

1. The weather changes if a change is due; ground covers build up or fade.
2. Deliver messages that have arrived: orders, directives, reports, signals.
3. Move generals and commanders.
4. Observe: who sees what.
5. Each block works out what it's doing from its orders, formation, morale and
   cohesion.
6. Resolve fire.
7. Resolve charges, melee and pursuit.
8. Move blocks. Blocks that overlap ease apart.
9. Apply losses.
10. Update morale, cohesion and fatigue; routs spread.
11. Blocks and commanders send the reports that are due.
12. Update each side's picture from direct observation and arrived reports.
13. Fire the reactions and hooks the tick's events set off.
14. Check reinforcements and the end of the battle.

### 6.6 Blocks and scale

Block size is the War Pack's choice. Rules count men and elements, so they scale
with it. WarSim must handle several hundred blocks per battle, which needs a
spatial index for anything that searches for nearby blocks.

A block stands on a **footprint**: a rectangle of its formation's frontage and
depth, centred on its position and turned to its facing. Hosts draw the same
rectangle. Blocks meet edge to edge, not centre to centre:

- **Spacing.** A marching block never steps into a friend, and closes with an
  enemy only to half the hand-to-hand gap (`combat.melee_gap`). When something is
  in its way it edges round it, on the side away from it, or closes up to it.
- **Contact.** Two blocks within the hand-to-hand gap fight, and break off when
  they are twice that apart. Charges start at `charge_distance` from the target's
  footprint. A block locked hand to hand holds its facing: it can't wheel about
  to meet a blow on its flank.
- **Aspect.** Where a blow lands is judged from the nearest point of the target's
  footprint, so everything in front of a wide line strikes its front, and the
  flanks begin at its ends.
- **Easing apart.** Blocks left overlapping, by a rout, a wheel or a change of
  formation, ease apart a little each second; the one moving gives way to the one
  standing still. Overlaps under a metre are let be.

Fire ranges are still measured centre to centre.

### 6.7 Truth and pictures

Hosts give a player only their side's picture. A spectator host (AI against AI)
and the aftermath may show the truth. A player's view during a battle never
does.

## 7. Command and information

### 7.1 The chain of command

```
You (the general)
 └─ directive, over a link ─→ commander (WarBrain, e.g. Marshal Ney)
                                └─ orders, over a link ─→ blocks
```

- **Commands nest** as deep as the War Pack likes: army, corps, division,
  brigade, block. In preparation the player can regroup blocks between commands
  and choose who leads each.
- **Commanders** are on the map. Each has a position, sight and an effect on the
  morale of nearby troops. Each is played by WarBrain with a personality from the
  War Pack (section 9.3).
- **Directives** in the first set: hold an area, advance to a line, attack an
  objective, screen a sector, hold a flank back, wait in reserve, withdraw to a
  place. A directive can carry limits ("no further than the brook") and a
  trigger: a time, a signal, or a condition such as "when the enemy reaches the
  farm".
- **Orders** in the first set: hold, move, attack, guard and change formation.
  A move may name the facing to take at the end: the block wheels to it there,
  then holds. A guard holds a post, facing a given way if told, and goes out to
  meet any enemy block its side sees within a radius of the post (the nearest
  first), then comes back. It lets routing enemies go, and stands until given
  another order. A block's capabilities add others, such as bombard an area, dig
  in or scout.
- **Signals** go out to every command within reach of their link at once, such as
  a trumpet call, flags, a flare or a radio net. Directives can wait for a signal.

### 7.2 Direct orders

The general may order any block directly. Nothing forbids it, but it costs:

- The messenger rides from wherever the general is, which may be far from the
  block.
- The general decides on older reports than the commander on the spot has.
- The block leaves its commander's control until the general hands it back, so
  the commander doesn't override the order: it answers to the general, and its
  commander's orders no longer reach it. The general hands it back explicitly
  (`Attach`), and can put it under another commander the same way.

A **drill** is a standing order for one block to take up a formation by itself
when it sees something: "open ranks if elephants cross the stream, then rally
on the standard". Its cue is the enemy types the block takes what it sees for
(by tag), and optionally a line the enemy must cross or a distance. It names
the formation to take up and what to do after, a move or a guard, or holding.

- **Set beforehand.** Before the battle a drill takes effect at once. During
  the battle it rides like an order.
- **On the block's own eyes.** The block judges its cue from what it sees itself,
  not from its general's picture or the truth. An unsure sighting can mistake one
  type for another sharing its first tag, so a drill can misfire, or fail to fire.
- **Once.** It outlasts new orders until it fires or is cleared. Once it fires,
  the next order replaces what it started. A block routing or locked hand to
  hand doesn't drill, and stays armed.
- **Heard of late.** The general learns that it fired, or that it was cleared,
  only from the block's next report, or by watching it happen.

### 7.3 Links

Orders, directives, reports and signals travel over links that War Packs define:

```ron
links: {
    "runner":  (speed: 3, base_delay: 10, capture_risk: 0.3, readable: true),
    "courier": (speed: 6, base_delay: 20, capture_risk: 0.2, readable: true),
    "flags":   (instant: true, base_delay: 5, range: 1500, needs_line_of_sight: true),
    "radio":   (instant: true, base_delay: 3, range: 15000, jam_resist: 0.2, emits: 1.0),
}
```

- **Delay** is the base delay plus distance divided by speed, or the base delay
  alone when the link is instant.
- **Capture risk** applies when the route passes near the enemy. If a captured
  message is `readable`, it can join the enemy's picture.
- **Jamming:** a block with a `jammer` creates a field that can block instant
  links sent or received within its radius, resisted by `jam_resist`. A
  messenger rides through.
- **Emission:** a link that `emits` can reveal the sender's position to enemy
  direction-finding.
- **Fallback:** each block type and commander lists its links in order of
  preference. When one fails or is out of range, the next is used.

WarComputer decides each transmission: its delay, and whether it is delivered,
lost or intercepted. WarSim moves messages on the map.

### 7.4 The picture

Every piece a player or WarBrain sees is an entry in its side's picture:

```
Cohort III (yours)   at (1520, 1830) ±40 m · Shaken · ~410 men · "engaged with a warband"
                     seen 14:27 · reached you 14:32 · by runner
Contact 7 (enemy)    around (1500, 1500) ±150 m · warband? · ~800 men (650 to 950)
                     seen 14:25 by Cohort III · came in with its report
```

- **Entries:** identity (for enemies: a guessed type with a confidence), position
  and an area of uncertainty, facing, strength as a range, apparent morale state,
  activity, when it was seen, when the report arrived, and its source.
- **Enemy contacts get their own ids.** The picture never reveals an enemy
  block's true id. Two sightings may be one block or two.
- **Blocks are told apart only up close.** A sighting tells one block from its
  neighbours when it is clear enough: near enough for the observer's skill
  (`intel.resolve`), or while fighting it, firing at it or under its fire.
  Fainter sightings of blocks within `intel.group_gap` of each other are one
  group: an area, a strength range, the type most of it is taken for, and a
  count of blocks that is always a range, so it never says for certain how many
  blocks are there, even when there is one. A group can't be attacked. The engine
  refuses the order, for WarBrain as for players. A block told apart stays
  so until it is lost. A block told apart from a group names the group it came
  from, and so does a group that splits off when its blocks part. A pack that
  leaves `resolve` at 1 tells every sighting apart.
- **Every contact says where its news came from:** the holder's own eyes, a
  report, or the briefing; when it was seen, and when it reached the holder.
- **Your own army is in the fog too.** You know where a block was, and how it
  was doing, when its last report left. A War Pack decides what blocks report
  and how often. A modern pack may give live positions of your own blocks over
  radio, until jammed.
- **Direct observation is live.** What the general can see from where it stands
  updates every tick, with full accuracy for that distance. Commanders' own
  sight reaches their picture live, and yours by report.
- **Acknowledgements are reports.** You know a messenger left; you learn that it
  arrived when the block or commander reports back.
- **Entries age.** An enemy's area of uncertainty grows with time. An entry no
  one has confirmed for long enough becomes "contact lost" and stays where it
  was last seen.

### 7.5 What makes a report accurate

- **The observer's skill:** scouts and light cavalry judge well, line infantry
  badly.
- **Distance, and how long the observer watched.**
- **Concealment:** terrain, formation, dead ground.
- **Conditions:** smoke, dust, rain, fog, darkness.
- **Enemy screening,** which drives scouts back before they get close.
- **Optics and sensors** from the War Pack: a telescope, binoculars, a balloon,
  radar, a drone.

Numbers arrive as ranges. Types arrive as guesses with a confidence. Both
sharpen with better observation.

### 7.6 Where the general stands

| Position | Gains | Costs |
| --- | --- | --- |
| On a hill behind the centre | Wide view; the shortest average ride to every block | Far from the flanks |
| Just behind one sector | Sees it live; nearby troops recover morale faster | Blind to the rest; in danger |
| Far back | Safe | Everything arrives late |

Commanders face the same trade-offs for their own sector, which is why they react
faster than the general. Section 12 covers what happens when a general or
commander is hit or captured.

## 8. The course of a battle

### 8.1 Briefing

The scenario gives each side:

- **Its army:** blocks with strength, quality, fatigue, morale and supplies, and
  the commanders available.
- **Conditions:** weather, ground, start time, daylight left, and who benefits from
  waiting (reinforcements on the way, supplies running out).
- **Intelligence:** initial reports, never the truth. For example:
  ```
  Enemy main body · from scouts, 40 min ago · 6 km north
    about 7,000 men (5,500 to 8,500)
    heavy infantry: many · cavalry: some · missile troops: few?
    unknown: anything behind the ridge
  ```
  In the scenario, each side's `intel` lists reports. Each names the enemy
  blocks it is about, which neither player nor WarBrain is told. It gives where
  they are thought to be and how far that may be off at the start, how old it
  is, and who it came from. It may say what type they are and how many men.
  Each report is a group (section 7.4) in the general's picture and every
  commander's from deployment on. It ages from the start of the battle and gives
  way to what is seen. Front-ends get the briefing as it was given, kept all
  battle.
- **Starting positions:** in camp, in marching column, or already in battle order.

### 8.2 Preparation

Time runs from the start of preparation. Every action costs it, and time is what
the enemy needs to strike.

| Action | Gains | Costs |
| --- | --- | --- |
| Organise commands | Commands, and a commander for each | Cheap now, costly once fighting starts |
| Lay out | A sector, depth, formation and directive for each command | Nothing until carried out |
| Deploy or re-form | Blocks in place | Time, by distance and drill; blocks on the move are disordered |
| Scout | Better estimates; hidden enemies found | Time; scouts can be caught; enemy screens blunt it |
| Screen | The enemy's scouts learn less | Ties up light troops |
| Fortify | Stakes, ditches, redoubts or trenches, as the pack allows | Hours |
| Rest and feed | Fatigue recovers | Time |
| Wait | Nothing by itself | Daylight and supplies; the enemy may attack or be reinforced |
| Attack | The battle starts now | Your army fights in whatever state it's in |

- **Layout works on commands, not single blocks.** You mark a battle line, then
  give each command a sector, a depth (how many lines), a formation and a
  directive.
- **War Packs ship layout templates** from history, such as the Roman three
  lines, a phalanx with cavalry on the wings, or Frederick's oblique order. You
  pick one and adjust it.
- **Hidden reserves need no special rule.** A block out of the enemy's sight is
  not in the enemy's picture.

### 8.3 Being caught off guard

- **Disorder:** blocks in column, changing formation or just off the march fire
  less, have weaker flanks and break more easily. Disorder wears off with time.
- **Surprise:** an attack by a force that was not in the target's picture adds a
  morale shock.
- **Fatigue and hunger** lower how well troops fight.

All numbers for these come from War Packs.

### 8.4 When the battle starts

The battle phase begins at the first engagement between the sides, when the
sides commit, or on a trigger the scenario sets (dawn, a signal). There is no
Ready button. Striking early catches the enemy unready, but you are unready too.

### 8.5 When the battle ends

- An army breaks when too few of its men are still fighting.
- A scenario's victory conditions are met (objectives held, a time reached).
- Time runs out, or daylight does, as the scenario says.
- A player quits. For now, quitting is how a side refuses battle.

## 9. WarBrain: the commanders

### 9.1 Three seats

- **The enemy general:** commands a whole side, through its own commanders.
- **Your commanders:** carry out your directives with their own judgement, and
  react to what happens in their sector before you hear of it.
- **The advisor:** judges your side's situation and makes suggestions, with no
  authority. For example: "Your left flank is open; their cavalry could reach it
  in 20 minutes."

In every seat WarBrain reads only its side's picture, gives orders only through
the same commands as a player, and takes its randomness from a generator seeded
by the host.

### 9.2 Structure

- **The general's level:** posture (attack, defend, delay), the layout, the
  directives to each command, when to commit the reserve, and when to strike.
- **The commander's level:** turns a directive into orders for its blocks.
- **The block's level:** targets, closing in, falling back, rallying.
- **In preparation:** scouting, choosing a layout template from the intelligence
  and its doctrine, and spotting the moment to strike, such as an enemy caught
  in column.

### 9.3 Doctrine and personalities

Both come from War Packs.

```ron
commanders: {
    "ney":     (name: "Marshal Ney", aggression: 0.9, initiative: 0.8, caution: 0.1),
    "grouchy": (name: "Marshal Grouchy", aggression: 0.4, initiative: 0.1),
}
```

- **Personality:** aggression, initiative (how far it departs from orders when
  the situation changes), caution, and skill (how often and how well it judges).
- **Doctrine:** what a side's commanders value, written per tag. It covers how
  far to look for targets, the odds at which to attack, which targets to prefer,
  how far behind the line a commander rides, and how early to send orders given
  the expected delay.

### 9.4 Explainable judgement

WarBrain scores options as a sum of named factors, with weights from doctrine.
The same factors that make doctrine tunable give the advisor its reasons: "Charge
the battalion at the farm: it's wavering and you'd hit its flank. Predicted 2.4
to 1."

New commanders with their own logic implement the `Commander` trait in Rust.

## 10. War Packs

### 10.1 One format

A War Pack can be an era, a battle, a set of art, a rules variant or anything
else. It can build on other packs. A Napoleonic pack and a Waterloo pack that
builds on it are both just War Packs.

### 10.2 Layout

```
packs/waterloo/
  pack.ron              the manifest
  rules.ron             WarComputer rules and modifiers
  blocks.ron            block types, weapons, formations
  terrain.ron
  weather.ron           weather kinds and ground covers
  links.ron
  reactions.ron         reactions
  hooks.wasm            hooks, if the pack has any
  doctrine.ron          doctrine, layout templates, commanders
  scenarios/
    waterloo.ron        map, sides, order of battle, briefing, intelligence,
                        weather, reinforcements, victory conditions
  art.ron               art keys mapped to files
  art/
```

A pack may split its sections across files however it likes. The manifest lists
them.

```ron
(
    id: "waterloo",
    name: "Waterloo, 18 June 1815",
    version: "0.1.0",
    authors: ["..."],
    license: "CC-BY-SA-4.0",
    depends: ["napoleonic"],
    files: ["rules.ron", "blocks.ron", "doctrine.ron", "scenarios/waterloo.ron", "art.ron"],
)
```

### 10.3 Building on other packs

- Packs load in dependency order.
- A later pack overrides an earlier one by key. Maps merge key by key; values and
  lists are replaced.
- So a Waterloo pack lists only what it changes:

  ```ron
  blocks: {
      "guard_infantry": (morale: 0.95),
  }
  ```

### 10.4 Art

- War Packs supply art for each block type and side, with variants for state
  (formed, disordered, routing, unknown). They also supply the table surface,
  map style, messenger tokens and the hands that move the pieces.
- The engines never see art. A block's type, side, tags and state are the keys
  the front-end looks art up by.
- The game ships a plain default set, so a pack works without art.

### 10.5 Checking a pack

- Each engine validates the sections it owns and reports every problem at
  once, each with its section and key. The pack loader does the same for
  manifests and files.
- The command-line tool (`cw-cli --check`) checks every pack: it names the file
  each problem is in, warns about definitions no scenario uses, checks that the
  art a pack names is there, and fights one battle in each scenario. CI runs
  it. It also runs AI-against-AI battles for balance.

### 10.6 Licence

War Packs in this repository are licensed under CC BY-SA 4.0, as `data/` is
today. Every pack states its licence in its manifest.

## 11. From today's code

### 11.1 Where the code stands

| Today | Target |
| --- | --- |
| `crates/sim` (`cw-sim`) | `engines/warsim` (`warsim`) |
| Eras and scenarios in `data/`; the battle list and menu art hardcoded in `web/` | War Packs in `packs/` |
| Unit classes (infantry, cavalry, artillery), terrain kinds and orders are fixed lists in code | Open vocabulary from War Packs |
| Some rules and constants live in the sim and the AI | All rules in WarComputer, all numbers in War Packs |
| Orders ride by courier only; couriers can't be caught | Links, signals, jamming, reports |
| Players and the AI see their own army perfectly; the browser receives every block's true position and hides what it shouldn't show | Pictures built from reports; front-ends receive only the picture |
| Deployment is frozen; the battle starts when every side is ready | Briefing, preparation with the clock running, battle from first engagement |
| One AI general with doctrine in code; it deploys only artillery | Three seats; doctrine and personalities from War Packs |

### 11.2 Order of work

Every step keeps the build and tests green, and lands in its own commits.

0. Record today's battle checksums, so the refactors in steps 1 and 2 can show
   they change nothing.
1. Rename `cw-sim` to WarSim. Move `data/` into War Packs with manifests. Add
   `cw-pack`. Move the battle list and menu art into packs.
2. Open vocabulary. Move constants into War Packs and the sim's remaining rules
   into WarComputer.
3. Modifiers, formations, and cohesion (disorder, fatigue, surprise).
4. The chain of command, links, signals and reports. Pictures for every side,
   including your own army. Front-ends receive only the picture.
5. The phases (briefing, preparation, battle, aftermath) and the clock controls.
6. WarBrain's three seats, with doctrine and personalities from War Packs,
   explainable judgement, and play in preparation.
7. The front-end's planning map and war table, animations driven by reports, and
   art from War Packs.
8. Reinforcements, objectives and victory conditions.
9. A Waterloo War Pack, written with no engine changes.
10. Weather (section 5.4), then reactions, then hooks (section 5.5).

### 11.3 Waterloo as the test

| Waterloo needs | Provided by |
| --- | --- |
| Squares against cavalry; column against line | Formations and modifiers |
| Napoleon over Ney and the corps commanders | The chain of command |
| Wellington's troops behind the crest | Line of sight and the picture |
| Ney's massed cavalry charges; Grouchy's literal reading of orders | Commander personalities |
| The Prussians arriving in the afternoon | Reinforcements |
| Ground soaked by the night's rain; the cannonballs that buried themselves in it | Weather, mud and modifiers |
| Hougoumont and La Haye Sainte | A fortified-farm terrain kind and objectives |

## 12. Open questions

- **Blocks during play:** can players merge or split blocks, or only regroup them
  into commands?
- **Handing a block back:** today the general hands a block back explicitly.
  Should the next directive to its old command return it too?
- **When a general or commander falls:** what happens when one is hit or
  captured? Delays while a successor takes over, a morale shock, or rules set by
  the War Pack?
- **Pausing for news:** should the clock pause when an urgent report arrives? On
  by default or not, and what counts as urgent?
- **The licence of code in War Packs:** CC BY-SA suits data, not code. Which
  licence must a pack's hooks carry, and does hook code running inside the AGPL
  engine have to be AGPL?
- **Daylight:** a battle's start time, dusk and night, and what darkness does to
  sight, movement and command.
- **WarBrain and the campaign map:** WarBrain depends on WarSim's types. If it is
  to command on a future campaign map too, the shared vocabulary (ids, commands,
  pictures) moves into a small crate of its own.
- **More morale states:** should a War Pack be able to add states beyond the
  four behaviours, such as pinned under fire? Each new behaviour needs code in
  WarSim and WarBrain, so a pack could only add states that reuse one.
- **Multiplayer:** how two humans share the clock, and what refusing battle
  means.
- **The campaign map:** a future campaign layer writes the briefing (an army
  that force-marched arrives tired). Its design is out of scope here.
