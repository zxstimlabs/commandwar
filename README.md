# CommandWar

A real-time battle game across the eras of history, played as the general. Deploy
your army, then command it by messenger: your orders take time to arrive, you see
only what your troops can see, and the battle is decided by terrain, morale and
timing as much as by numbers.

**Play the prototype at [commandwar.com](https://commandwar.com).** The first era
is the Roman Republic. Lead Scipio Africanus or Hannibal Barca at the
[Battle of Zama](packs/zama/README.md), or face the Gallic host at The Brook.

> CommandWar is an early prototype. Expect rough edges, missing features and
> balance changes.

## How a battle works

- **Deployment.** Place your units within your zone and give opening orders.
- **Orders by messenger.** Once the battle starts, every order rides out from your
  general's position and arrives after a delay. Keep your general close behind
  the line.
- **Terrain and fog of war.** Hills, ridges, woods and villages block sight. Units
  on a reverse slope or in dead ground are hidden until someone can see them.
- **Morale decides battles.** Losses, flank and rear attacks, charges and nearby
  routs shake units. Units go from Steady to Shaken, Wavering and Routing. An army
  breaks when too few of its men are still fighting.

### Controls

| Action | Input |
| --- | --- |
| Place units during deployment | Drag them; Q / E to turn them |
| Cycle a selected block’s formation | R |
| Begin the battle | Enter |
| Select a unit / add to the selection | Click / Shift-click |
| Select several units | Shift-drag a box |
| Clear the selection | Escape |
| Move, or attack the visible enemy under the cursor | Right-click |
| Hold position | H |
| Move your general | Click the general's flag (or press G), then right-click |
| Give a directive | Select a numbered flag or a commander, choose a task and a map point, then set the start condition |
| Release a directive waiting for a signal | During battle, click the matching signal under Commanders |
| Inspect an enemy unit | Click it |
| Pan / zoom / fit the map | Drag the map, WASD or arrow keys / mouse wheel / F |
| Pause / speed | Space / 1 to 4 |

The battle page takes options in its address: `/battle?scenario=the_ridge` for
the Napoleonic test scenario, `seed=123` for a repeatable battle, `side=1` to
play the other army and `spectate=1` to watch the AI fight itself.

## The engines

Three engines do the work, written in Rust so the same code runs in the browser
(through WebAssembly) and, later, in a desktop game. The design they are growing
into is in [docs/specifications.md](docs/specifications.md).

- **WarComputer** (`engines/warcomputer`) holds the rules. It resolves fire,
  melee, charges and pursuit into killed, wounded and captured, tracks morale, and
  predicts odds and combat power. It knows nothing about maps or orders.
- **WarSim** (`engines/warsim`) is the battle itself: the map, line of sight,
  movement, orders carried by messengers and the tick loop. It holds the true
  state and asks WarComputer for every outcome.
- **WarBrain** (`engines/warbrain`) is the AI general. It sees only what its army
  can see and gives the same orders a player can, with the same messenger delays.
  It judges fights with WarComputer's odds.

Around them:

| Path | What it is |
| --- | --- |
| `crates/math` | Fixed-point numbers, vectors and a seeded random number generator |
| `crates/game` | Runs a battle with WarBrain commanders and records the command log |
| `crates/wasm` | WebAssembly bindings for the browser |
| `crates/cli` | Headless AI-against-AI battle runner for balance work |
| `crates/pack` | Finds, orders and merges War Packs |
| `packs/` | War Packs: eras, battles and anything else, in RON |
| `web/` | The browser game: TypeScript, PixiJS and Vite |

**Battles are deterministic.** The same seed and the same orders always give the
same battle on every machine. The simulation uses fixed-point maths and a seeded
generator, never floating point or hash map ordering. Replays and lockstep
multiplayer depend on this.

## Building and running

You need:

- [rustup](https://rustup.rs). The toolchain version is pinned in
  `rust-toolchain.toml` and installs itself on first use.
- [wasm-pack](https://github.com/drager/wasm-pack)
- [Bun](https://bun.sh) and Node.js 22.12 or later

Run the game locally:

```sh
cd web
bun install
bun run dev
```

Test the engines and the simulation:

```sh
cargo test --workspace
```

Fight 200 AI-against-AI battles and print the balance, narrate one battle in
detail, or list the battles the War Packs hold:

```sh
cargo run --release -p cw-cli -- --battles 200 --scenario the_brook
cargo run --release -p cw-cli -- --trace 7
cargo run --release -p cw-cli -- --list
```

## Contributing

Contributions are welcome: new War Packs (eras, battles), AI improvements, combat
modelling, the interface and bug fixes. Read [CONTRIBUTING.md](CONTRIBUTING.md)
first. You'll be asked to sign a short contributor agreement on your first pull
request.

## License

Copyright © 2026 Pyhash LLC and the CommandWar contributors.

- **Code** is licensed under the [GNU Affero General Public License v3.0 or
  later](LICENSE). You can use, study, change and share it. If you distribute a
  modified version, or run one as an online service, you must share its source
  under the same license.
- **War Packs** in `packs/` are licensed under [Creative Commons
  Attribution-ShareAlike 4.0](packs/LICENSE).
- **The CommandWar name and logo** are trademarks and are not covered by these
  licenses. Forks are welcome under another name. See
  [TRADEMARKS.md](TRADEMARKS.md).
