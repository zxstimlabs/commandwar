//! Headless battle runner: AI against AI, many times, for balance and calibration.
//!
//!   cargo run --release -p cw-cli -- [--scenario ID] [--battles N] [--seed S]
//!                                    [--threads T] [--packs DIR] [--verbose]
//!   cargo run --release -p cw-cli -- --trace SEED [--every MIN]   one battle, narrated
//!   cargo run --release -p cw-cli -- --list                       the battles in the packs
//!   cargo run --release -p cw-cli -- --check                      check every pack (see `check`)

mod check;

use std::path::PathBuf;
use std::thread;
use std::time::Instant;

use cw_game::{Game, battles, load_world};
use cw_pack::Library;
use warsim::{Event, MoraleState, Phase, SideId, World};

struct Args {
    packs: PathBuf,
    scenario: String,
    list: bool,
    /// Check the packs instead of fighting.
    check: bool,
    battles: u32,
    seed: u64,
    threads: usize,
    verbose: bool,
    /// Narrate this one battle instead of running many.
    trace: Option<u64>,
    /// Minutes between unit snapshots in a trace.
    every: u32,
}

fn parse_args() -> Result<Args, String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut a = Args {
        packs: root.join("packs"),
        scenario: "the_brook".into(),
        list: false,
        check: false,
        battles: 50,
        seed: 1,
        threads: thread::available_parallelism().map_or(4, |n| n.get()),
        verbose: false,
        trace: None,
        every: 10,
    };
    let mut it = std::env::args().skip(1);
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--packs" => a.packs = value()?.into(),
            "--scenario" => a.scenario = value()?,
            "--list" => a.list = true,
            "--check" => a.check = true,
            "--battles" => a.battles = value()?.parse().map_err(|e| format!("--battles: {e}"))?,
            "--seed" => a.seed = value()?.parse().map_err(|e| format!("--seed: {e}"))?,
            "--threads" => a.threads = value()?.parse().map_err(|e| format!("--threads: {e}"))?,
            "--verbose" | "-v" => a.verbose = true,
            "--trace" => a.trace = Some(value()?.parse().map_err(|e| format!("--trace: {e}"))?),
            "--every" => a.every = value()?.parse().map_err(|e| format!("--every: {e}"))?,
            "--help" | "-h" => {
                println!(
                    "AI-vs-AI battle runner\n\n  --scenario ID  the battle to fight (the_brook)\n  --battles N    battles to fight (50)\n  --seed S       first seed (1)\n  --threads T    worker threads\n  --packs DIR    the War Packs folder (packs/)\n  --list         list the battles in the packs\n  --check        check every pack: problems, unused definitions, art, one battle each\n  --verbose      log each battle\n  --trace SEED   narrate one battle\n  --every MIN    minutes between snapshots in a trace (10)"
                );
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other}; try --help")),
        }
    }
    Ok(a)
}

/// Prints what `check` finds in the packs under `root`; the exit code is 1 if
/// anything is wrong, 0 if there are only warnings or nothing at all.
fn run_check(root: &std::path::Path) -> i32 {
    let files = match cw_pack::read_dir(root) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let findings = check::check(&files, &check::art_files(root), true);
    for f in &findings {
        println!("{f}");
    }
    let errors = findings.iter().filter(|f| f.level == check::Level::Error).count();
    let warnings = findings.len() - errors;
    let packs = files.keys().filter(|p| p.ends_with("/pack.ron")).count();
    println!("{packs} packs checked: {errors} errors, {warnings} warnings");
    i32::from(errors > 0)
}

#[derive(Clone, Debug, Default)]
struct Outcome {
    seed: u64,
    winner: Option<SideId>,
    minutes: u32,
    /// Per side: (killed, wounded, captured, start strength).
    losses: Vec<(u32, u32, u32, u32)>,
    routs: u32,
    checksum: u64,
}

fn fight(library: &Library, scenario: &str, seed: u64) -> Result<Outcome, String> {
    let world = load_world(library, scenario, seed)?;
    let sides: Vec<SideId> = world.sides.iter().map(|s| s.id).collect();
    let mut game = Game::new(world, &sides, seed);
    let mut routs = 0;
    // Deployment takes no battle time; cap it in case an AI never readies.
    for _ in 0..10 {
        game.step();
        if game.world.phase != Phase::Deployment {
            break;
        }
    }
    while !game.is_over() {
        for e in game.step() {
            if let Event::MoraleChanged { to: MoraleState::Routing, .. } = e {
                routs += 1;
            }
        }
        if game.world.tick > game.world.max_ticks + 10 {
            return Err(format!("seed {seed}: battle did not end"));
        }
    }
    let w = &game.world;
    let losses = w
        .sides
        .iter()
        .map(|s| {
            w.units.iter().filter(|u| u.side == s.id).fold((0, 0, 0, 0), |acc, u| {
                (acc.0 + u.losses.killed, acc.1 + u.losses.wounded, acc.2 + u.losses.captured, acc.3 + u.start_men)
            })
        })
        .collect();
    let winner = match w.phase {
        Phase::Ended { winner } => winner,
        _ => None,
    };
    Ok(Outcome { seed, winner, minutes: w.tick / 60, losses, routs, checksum: w.checksum() })
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    if args.check {
        std::process::exit(run_check(&args.packs));
    }
    let library = cw_pack::read_dir(&args.packs).and_then(|files| Library::new(&files)).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    if args.list {
        for b in battles(&library) {
            let note = if b.experimental { "  (experimental)" } else { "" };
            println!("{:<16} from pack {}{note}", b.id, b.pack);
        }
        return;
    }
    let scenario = args.scenario.as_str();
    let probe = load_world(&library, scenario, 0).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let side_names: Vec<String> = probe.sides.iter().map(|s| s.name.clone()).collect();
    if let Some(seed) = args.trace {
        trace(&library, scenario, seed, args.every);
        return;
    }
    println!("{} — {} battles, {} threads", probe.name, args.battles, args.threads);

    let started = Instant::now();
    let seeds: Vec<u64> = (0..u64::from(args.battles)).map(|i| args.seed + i).collect();
    let mut outcomes: Vec<Outcome> = thread::scope(|s| {
        let chunks = seeds.chunks(seeds.len().div_ceil(args.threads.max(1)).max(1));
        let handles: Vec<_> = chunks
            .map(|chunk| {
                let library = &library;
                s.spawn(move || chunk.iter().map(|&seed| fight(library, scenario, seed)).collect::<Vec<_>>())
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("worker panicked")).collect::<Result<Vec<_>, _>>()
    })
    .unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    outcomes.sort_by_key(|o| o.seed);
    let elapsed = started.elapsed();

    if args.verbose {
        for o in &outcomes {
            let winner = o.winner.map_or("draw".to_string(), |w| side_names[w.index()].clone());
            let losses: Vec<String> = o.losses.iter().map(|l| (l.0 + l.1 + l.2).to_string()).collect();
            println!(
                "seed {:>5}  {:>3} min  {:<10} losses {:<12} routs {:>2}  checksum {:016x}",
                o.seed,
                o.minutes,
                winner,
                losses.join(" / "),
                o.routs,
                o.checksum
            );
        }
    }

    let n = outcomes.len().max(1) as f64;
    println!();
    for (i, name) in side_names.iter().enumerate() {
        let wins = outcomes.iter().filter(|o| o.winner == Some(SideId(i as u8))).count();
        let (k, w, c, start) = outcomes.iter().fold((0u64, 0u64, 0u64, 0u64), |acc, o| {
            let l = o.losses[i];
            (acc.0 + u64::from(l.0), acc.1 + u64::from(l.1), acc.2 + u64::from(l.2), acc.3 + u64::from(l.3))
        });
        let pct = |v: u64| 100.0 * v as f64 / start.max(1) as f64;
        println!(
            "{name:<12} wins {:>5.1}%   avg losses {:>5.1}% (killed {:.1}%, wounded {:.1}%, captured {:.1}%)",
            100.0 * wins as f64 / n,
            pct(k + w + c),
            pct(k),
            pct(w),
            pct(c)
        );
    }
    let draws = outcomes.iter().filter(|o| o.winner.is_none()).count();
    let minutes: f64 = outcomes.iter().map(|o| f64::from(o.minutes)).sum::<f64>() / n;
    let routs: f64 = outcomes.iter().map(|o| f64::from(o.routs)).sum::<f64>() / n;
    println!("draws {:.1}%   avg length {minutes:.0} min   avg routs {routs:.1}", 100.0 * draws as f64 / n);

    // Determinism self-check: the first battle again must match bit for bit.
    if let Some(first) = outcomes.first() {
        let again = fight(&library, scenario, first.seed).expect("rerun");
        let ok = again.checksum == first.checksum;
        println!("determinism check (seed {}): {}", first.seed, if ok { "ok" } else { "MISMATCH" });
        if !ok {
            std::process::exit(1);
        }
    }
    println!("{} battles in {:.2}s", outcomes.len(), elapsed.as_secs_f64());
}

/// Fights one battle and narrates it: every charge, rout, rally and loss, plus a
/// snapshot of every unit at a fixed interval.
fn trace(library: &Library, scenario: &str, seed: u64, every_min: u32) {
    let world = load_world(library, scenario, seed).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let sides: Vec<SideId> = world.sides.iter().map(|s| s.id).collect();
    let mut game = Game::new(world, &sides, seed);
    for _ in 0..10 {
        game.step();
        if game.world.phase != Phase::Deployment {
            break;
        }
    }
    let name = |w: &World, id: warsim::UnitId| {
        let u = w.unit(id);
        format!("{} ({})", u.name, w.side(u.side).name)
    };
    let every = every_min.max(1) * 60;
    loop {
        let events = game.step();
        let w = &game.world;
        let clock = format!("{:>3}:{:02}", w.tick / 60, w.tick % 60);
        for e in &events {
            let line = match e {
                Event::Charge { unit, target, .. } => format!("{} charges {}", name(w, *unit), name(w, *target)),
                Event::MoraleChanged { unit, from, to, .. } => format!("{} {:?} -> {:?}", name(w, *unit), from, to),
                Event::UnitLost { unit, reason, .. } => format!("{} lost: {:?}", name(w, *unit), reason),
                Event::BattleEnded { winner, reason } => format!(
                    "battle ends ({reason:?}): {}",
                    winner.map_or("draw".to_string(), |s| w.side(s).name.clone())
                ),
                _ => continue,
            };
            println!("{clock}  {line}");
        }
        if w.tick.is_multiple_of(every) || game.is_over() {
            println!("{clock}  ---- snapshot");
            for s in &w.sides {
                println!(
                    "        {}: {:.0}% of men in fighting units",
                    s.name,
                    w.fighting_share(s.id).to_f64() * 100.0
                );
                for u in w.units.iter().filter(|u| u.side == s.id) {
                    let ammo = u.ammo.map_or(String::new(), |a| format!(" ammo {:.1}", a.to_f64()));
                    let status = match u.gone {
                        Some(g) => format!("{g:?}"),
                        None => format!("{:?} morale {:.2}", u.state, u.morale.to_f64()),
                    };
                    println!(
                        "          {:<22} {:>4}/{:<4} {:<24} at ({:>4.0},{:>4.0}) {:?}{}{}",
                        u.name,
                        u.men,
                        u.start_men,
                        status,
                        u.pos.x.to_f64(),
                        u.pos.y.to_f64(),
                        u.order,
                        if u.melee_with.is_some() { " IN MELEE" } else { "" },
                        ammo
                    );
                }
            }
        }
        if game.is_over() {
            break;
        }
    }
}
