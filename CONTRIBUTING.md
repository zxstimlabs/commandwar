# Contributing to CommandWar

Thank you for helping. Bug reports, new War Packs (eras and battles), AI and
combat improvements, interface work and documentation are all welcome.

## Before you start

- **Small fixes:** open a pull request directly.
- **Bigger changes,** such as a new mechanic, a new era or a change to how combat
  or the AI works: open an issue first to talk it through, so your work fits the
  direction of the game.
- **Contributor agreement:** on your first pull request, a bot asks you to sign
  the [Contributor License Agreement](CLA.md). You keep the copyright in your
  work. The agreement lets the project also offer CommandWar under other terms,
  such as a commercial edition, and promises that everything you contribute
  stays available as open source.

## Setting up

You need [rustup](https://rustup.rs) (the Rust toolchain installs itself from
`rust-toolchain.toml`), [wasm-pack](https://github.com/drager/wasm-pack),
[Bun](https://bun.sh) and Node.js 22.12 or later.

```sh
cargo test --workspace     # engines and simulation
cd web && bun install
bun run dev                # the game at http://localhost:5173
```

## Branches

| Branch | For | Site |
| --- | --- | --- |
| `develop` | Everyday work. Open pull requests against it. | [develop.commandwar.com](https://develop.commandwar.com) |
| `beta` | Testers try what is coming in the next release. | [beta.commandwar.com](https://beta.commandwar.com) |
| `main` | The release. | [commandwar.com](https://commandwar.com) |

Work moves one way, from `develop` to `beta` to `main`, and each push deploys
its branch's site. Maintainers promote `develop` to `beta` when a batch is ready
for testers, and `beta` to `main` once it has been tested.

## Checks your pull request must pass

CI runs these on every pull request. Run them all before you push:

```sh
scripts/check.sh            # or --no-web to skip the web build
```

It runs, in order:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --release
cargo run --release -p cw-cli -- --check      # every War Pack
cargo test -q -p warsim --features ts --lib export_typescript
cd web && bun run build
```

If you change a type the browser uses, the types step regenerates the
TypeScript definitions in `web/src/generated`: commit the result.

## Rules for the simulation

Battles must play out identically on every machine, for replays and multiplayer.
Code in `crates/math`, `engines/warcomputer`, `engines/warsim` and `engines/warbrain`
must follow these rules:

- **No floating point.** Use the fixed-point `Fx` type from `cw-math`.
- **No iteration over `HashMap` or `HashSet`.** Their order varies. Use `Vec`,
  `BTreeMap` or sorted keys.
- **Randomness only from the seeded generator** the simulation passes in. No
  system time or thread-local randomness.
- **Engines stay separate.** WarComputer knows nothing about maps or orders.
  WarBrain sees only what its army can see and gives orders through the same
  commands as a player.

Add a test for any change to combat, morale or the AI. For balance changes, show
before and after results from the AI-against-AI runner:

```sh
cargo run --release -p cw-cli -- --battles 200
```

## War Packs

Eras, battles and everything else the game is made of live in War Packs, under
`packs/`. A pack can build on others: The Brook builds on the Roman Republic.
[packs/README.md](packs/README.md) explains the format. A new battle needs no
code: once its pack is in `packs/`, the menu and the CLI list it.
Check yours with `cargo run --release -p cw-cli -- --check`. It lists every
problem at once, each with its file, warns about anything no scenario uses,
checks that the art your pack names is there, and fights one battle in each
scenario to see that it plays.

Historical accuracy matters, but the game comes first. Say in your pull request
where the numbers come from and what you simplified.

Contributions to `packs/` are licensed under
[CC BY-SA 4.0](packs/LICENSE), and the rest under the
[AGPL-3.0-or-later](LICENSE). Only submit work you created or have the right to
share under these licenses.

## Commits and pull requests

- Keep each pull request to one change, and each commit able to build and pass
  its tests.
- Write commit messages that say what changed and why.
- Follow the [trademark policy](TRADEMARKS.md) in forks and mods.
