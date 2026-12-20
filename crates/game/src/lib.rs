//! A playable battle: the simulated world plus whoever commands each side.
//!
//! Hosts (the web worker, a desktop engine, the CLI) create a `Game`, feed it the
//! human players' commands and call `step`. AI sides think on their own schedule.
//! Every accepted command is logged with its tick, so seed + log is a full replay;
//! the same log is what lockstep multiplayer will exchange.
//!
//! Battles come from War Packs: [`battles`] lists what a library offers and
//! [`load_world`] builds one.

use cw_pack::Library;
use warbrain::{Commander, GeneralAi, Personality};
use warsim::{Command, CommandError, Event, Phase, SideId, World};

/// A battle a library offers: one scenario of one War Pack.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct BattleEntry {
    /// The scenario's key, unique across the library.
    pub id: String,
    /// The pack that holds it.
    pub pack: String,
    /// From the pack's manifest: not balanced or finished yet.
    pub experimental: bool,
}

/// Every scenario in every pack: finished battles first, then by id.
pub fn battles(library: &Library) -> Vec<BattleEntry> {
    let mut out: Vec<BattleEntry> = library
        .manifests()
        .flat_map(|m| {
            let own = library.own(&m.id).map(|c| c.keys("scenarios")).unwrap_or_default();
            own.into_iter().map(|id| BattleEntry { id, pack: m.id.clone(), experimental: m.experimental })
        })
        .collect();
    out.sort_by(|a, b| a.experimental.cmp(&b.experimental).then_with(|| a.id.cmp(&b.id)));
    out
}

/// The world for scenario `id`, from the pack that holds it merged over the
/// packs it builds on.
pub fn load_world(library: &Library, id: &str, seed: u64) -> Result<World, String> {
    let pack = match library.defining("scenarios", id).as_slice() {
        [] => return Err(format!("no pack has a scenario named {id}")),
        [one] => one.to_string(),
        many => return Err(format!("more than one pack has a scenario named {id}: {}", many.join(", "))),
    };
    let content = library.resolve(&pack).map_err(|e| e.to_string())?;
    World::load(|s| content.section_ron(s), id, seed).map_err(|e| format!("{pack}: {e}"))
}

/// One accepted command, for replays.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LoggedCommand {
    pub tick: u32,
    pub side: SideId,
    pub command: Command,
}

pub struct Game {
    pub world: World,
    ais: Vec<(SideId, Box<dyn Commander>)>,
    log: Vec<LoggedCommand>,
    /// AI commands the world refused (a bug in the AI if this grows).
    pub ai_rejections: u32,
}

impl Game {
    /// A game where `ai_sides` are played by the default AI general.
    pub fn new(world: World, ai_sides: &[SideId], seed: u64) -> Game {
        let ais = ai_sides
            .iter()
            .map(|&side| {
                let ai: Box<dyn Commander> =
                    Box::new(GeneralAi::new(seed ^ (u64::from(side.0) << 32), Personality::default()));
                (side, ai)
            })
            .collect();
        Game::with_commanders(world, ais)
    }

    pub fn with_commanders(world: World, ais: Vec<(SideId, Box<dyn Commander>)>) -> Game {
        Game { world, ais, log: Vec::new(), ai_rejections: 0 }
    }

    pub fn is_ai(&self, side: SideId) -> bool {
        self.ais.iter().any(|(s, _)| *s == side)
    }

    /// A human player's command. Applied immediately at the current tick.
    pub fn command(&mut self, side: SideId, cmd: Command) -> Result<Vec<Event>, CommandError> {
        let events = self.world.apply(side, &cmd)?;
        self.log.push(LoggedCommand { tick: self.world.tick, side, command: cmd });
        Ok(events)
    }

    /// Lets the AI sides act, then advances one tick. During deployment no time
    /// passes, but AIs still get to deploy and declare themselves ready.
    pub fn step(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        for (side, ai) in &mut self.ais {
            let due = match self.world.phase {
                Phase::Deployment => true,
                Phase::Battle => self.world.tick.is_multiple_of(ai.think_every().max(1)),
                Phase::Ended { .. } => false,
            };
            if !due {
                continue;
            }
            let cmds = ai.think(&self.world.perceive(*side));
            for cmd in cmds {
                match self.world.apply(*side, &cmd) {
                    Ok(ev) => {
                        events.extend(ev);
                        self.log.push(LoggedCommand { tick: self.world.tick, side: *side, command: cmd });
                    }
                    Err(e) => {
                        if std::env::var_os("CW_DEBUG_AI").is_some() {
                            eprintln!("t{} side {} rejected {cmd:?}: {e}", self.world.tick, side.0);
                        }
                        self.ai_rejections += 1
                    }
                }
            }
        }
        events.extend(self.world.step());
        events
    }

    pub fn log(&self) -> &[LoggedCommand] {
        &self.log
    }

    pub fn is_over(&self) -> bool {
        matches!(self.world.phase, Phase::Ended { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIDGE: &str = "the_ridge";
    const BROOK: &str = "the_brook";

    fn library() -> Library {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
        Library::new(&cw_pack::read_dir(&root).unwrap()).unwrap()
    }

    fn ai_battle(seed: u64) -> Game {
        ai_battle_in(RIDGE, seed)
    }

    fn ai_battle_in(scenario: &str, seed: u64) -> Game {
        let world = load_world(&library(), scenario, seed).unwrap();
        let mut game = Game::new(world, &[SideId(0), SideId(1)], seed);
        while !game.is_over() && game.world.tick < 4 * 3600 {
            game.step();
        }
        game
    }

    #[test]
    fn lists_the_battles_in_the_packs() {
        let lib = library();
        let list: Vec<(String, String, bool)> =
            battles(&lib).into_iter().map(|b| (b.id, b.pack, b.experimental)).collect();
        assert_eq!(
            list,
            [("the_brook".into(), "the_brook".into(), false), ("the_ridge".into(), "the_ridge".into(), true)]
        );
        assert!(load_world(&lib, "nowhere", 1).unwrap_err().contains("no pack has a scenario named nowhere"));
    }

    #[test]
    fn ai_versus_ai_finishes_deterministically() {
        let a = ai_battle(11);
        assert!(a.is_over(), "battle still running at tick {}", a.world.tick);
        assert_eq!(a.ai_rejections, 0);
        let b = ai_battle(11);
        assert_eq!(a.world.checksum(), b.world.checksum());
        assert_eq!(a.log(), b.log());
    }

    #[test]
    fn roman_battle_finishes_deterministically() {
        let a = ai_battle_in(BROOK, 5);
        assert!(a.is_over(), "battle still running at tick {}", a.world.tick);
        assert_eq!(a.ai_rejections, 0);
        let b = ai_battle_in(BROOK, 5);
        assert_eq!(a.world.checksum(), b.world.checksum());
    }

    /// Today's battles, fought AI against AI, pinned bit for bit. If this fails, the
    /// battles now play out differently: expected after a change to the rules, the
    /// AI or the data (update the values), a bug after a refactor that should
    /// change nothing.
    #[test]
    fn pinned_battles() {
        let pinned: [(&str, u64, u64); 6] = [
            (RIDGE, 5, 0xe59a_b2b1_2839_613a),
            (RIDGE, 11, 0xb4cd_6de8_1152_58fe),
            (RIDGE, 21, 0x8730_c2c3_6cd6_0d39),
            (BROOK, 5, 0x2bcb_ba13_f9f8_fb0c),
            (BROOK, 11, 0x8df4_6e43_eaf8_5b9e),
            (BROOK, 21, 0x845c_a3d5_b800_9f87),
        ];
        for (scenario, seed, checksum) in pinned {
            let game = ai_battle_in(scenario, seed);
            assert_eq!(game.world.checksum(), checksum, "seed {seed}: got {:#018x}", game.world.checksum());
        }
    }

    #[test]
    fn replaying_the_log_reproduces_the_battle() {
        let original = ai_battle(21);
        // Replay with no AI at all: just the seed and the command log.
        let world = load_world(&library(), RIDGE, 21).unwrap();
        let mut replay = Game::with_commanders(world, Vec::new());
        let mut log = original.log().iter().peekable();
        loop {
            while let Some(c) = log.next_if(|c| c.tick == replay.world.tick) {
                replay.command(c.side, c.command.clone()).unwrap();
            }
            if replay.is_over() || replay.world.tick >= original.world.tick {
                break;
            }
            replay.step();
        }
        assert_eq!(replay.world.checksum(), original.world.checksum());
    }
}
