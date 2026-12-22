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
use warbrain::{Commander, CommanderAi, GeneralAi, Personality};
use warsim::{Command, CommandError, Event, LeaderId, Phase, Post, SideId, World};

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
    World::load_with_hooks(|s| content.section_ron(s), &content.hooks, id, seed).map_err(|e| format!("{pack}: {e}"))
}

/// One accepted command, for replays.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LoggedCommand {
    pub tick: u32,
    pub side: SideId,
    /// The commander who gave it; `None` for the general.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<LeaderId>,
    pub command: Command,
}

pub struct Game {
    pub world: World,
    ais: Vec<(SideId, Box<dyn Commander>)>,
    /// Every commander below the generals, on every side, played by WarBrain.
    leaders: Vec<(LeaderId, Box<dyn Commander>)>,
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

    /// A game where `ais` play their sides' generals. WarBrain plays every
    /// commander below a general, the human player's included.
    pub fn with_commanders(world: World, ais: Vec<(SideId, Box<dyn Commander>)>) -> Game {
        let leaders = world
            .leaders
            .iter()
            .map(|l| {
                let brain: Box<dyn Commander> = Box::new(CommanderAi::new(Personality::default()));
                (l.id, brain)
            })
            .collect();
        Game { world, ais, leaders, log: Vec::new(), ai_rejections: 0 }
    }

    /// A game with no AI at all, commanders included: for replaying a log with
    /// `replay_command`.
    pub fn replay(world: World) -> Game {
        Game { world, ais: Vec::new(), leaders: Vec::new(), log: Vec::new(), ai_rejections: 0 }
    }

    /// Applies a logged command as whoever gave it: a general or a commander.
    pub fn replay_command(&mut self, c: &LoggedCommand) -> Result<Vec<Event>, CommandError> {
        let post = c.by.map_or(Post::General(c.side), Post::Leader);
        let events = self.world.apply_as(post, &c.command)?;
        self.log.push(c.clone());
        Ok(events)
    }

    pub fn is_ai(&self, side: SideId) -> bool {
        self.ais.iter().any(|(s, _)| *s == side)
    }

    /// A human player's command. Applied immediately at the current tick.
    pub fn command(&mut self, side: SideId, cmd: Command) -> Result<Vec<Event>, CommandError> {
        let events = self.world.apply(side, &cmd)?;
        self.log.push(LoggedCommand { tick: self.world.tick, side, by: None, command: cmd });
        Ok(events)
    }

    /// Lets the AI generals and the commanders act, then advances one tick.
    /// During deployment no time passes, but AIs still get to deploy and declare
    /// themselves ready.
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
            let post = Post::General(*side);
            let cmds = ai.think(&self.world.perceive_as(post));
            self.ai_rejections += act(&mut self.world, &mut self.log, post, cmds, &mut events);
        }
        if self.world.phase == Phase::Battle {
            for (leader, brain) in &mut self.leaders {
                if !self.world.tick.is_multiple_of(brain.think_every().max(1)) {
                    continue;
                }
                let post = Post::Leader(*leader);
                let cmds = brain.think(&self.world.perceive_as(post));
                self.ai_rejections += act(&mut self.world, &mut self.log, post, cmds, &mut events);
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

/// Fights scenario `id` AI against AI to the end, twice, to check that it plays:
/// the battle must end in its time limit, the world must accept every AI
/// command, and both runs must agree bit for bit. Returns the first run.
pub fn trial(library: &Library, id: &str, seed: u64) -> Result<Game, String> {
    let fight = || -> Result<Game, String> {
        let world = load_world(library, id, seed)?;
        let sides: Vec<SideId> = world.sides.iter().map(|s| s.id).collect();
        let mut game = Game::new(world, &sides, seed);
        // Deployment takes no battle time: a few steps, in case an AI never readies.
        let limit = game.world.max_ticks + 10;
        let mut deploying = 0;
        while !game.is_over() {
            if game.world.phase == Phase::Deployment {
                deploying += 1;
                if deploying > 10 {
                    return Err(format!("{id}: the AIs never finished deploying"));
                }
            }
            if game.world.tick > limit {
                return Err(format!("{id}: the battle didn't end in its time limit"));
            }
            game.step();
        }
        if game.ai_rejections > 0 {
            return Err(format!("{id}: the world refused {} AI commands", game.ai_rejections));
        }
        Ok(game)
    };
    let first = fight()?;
    let again = fight()?;
    if first.world.checksum() != again.world.checksum() || first.log() != again.log() {
        return Err(format!("{id}: the same seed played out differently twice"));
    }
    Ok(first)
}

/// Applies an AI's commands as `post`, logging those accepted; returns how many
/// the world refused (a bug in the AI if any are).
fn act(
    world: &mut World,
    log: &mut Vec<LoggedCommand>,
    post: Post,
    cmds: Vec<Command>,
    events: &mut Vec<Event>,
) -> u32 {
    let side = world.side_of(post);
    let by = match post {
        Post::Leader(l) => Some(l),
        _ => None,
    };
    let mut rejected = 0;
    for cmd in cmds {
        match world.apply_as(post, &cmd) {
            Ok(ev) => {
                events.extend(ev);
                log.push(LoggedCommand { tick: world.tick, side, by, command: cmd });
            }
            Err(e) => {
                if std::env::var_os("CW_DEBUG_AI").is_some() {
                    eprintln!("t{} {post:?} rejected {cmd:?}: {e}", world.tick);
                }
                rejected += 1
            }
        }
    }
    rejected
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
            [
                ("the_brook".into(), "the_brook".into(), false),
                ("zama".into(), "zama".into(), false),
                ("the_ridge".into(), "the_ridge".into(), true)
            ]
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

    /// Every scenario in packs/, whoever wrote it: no test of its own needed.
    #[test]
    fn every_scenario_plays_to_the_end() {
        let lib = library();
        let all = battles(&lib);
        assert!(all.len() >= 3);
        for b in all {
            let game = trial(&lib, &b.id, 1).unwrap_or_else(|e| panic!("{e}"));
            assert!(game.is_over());
        }
    }

    #[test]
    fn generals_direct_and_commanders_lead() {
        let game = ai_battle(11);
        let log = game.log();
        // Each general's directives to his commanders...
        assert!(log.iter().any(|c| c.by.is_none() && matches!(c.command, Command::Direct { .. })));
        // ...and his commanders' orders to their blocks.
        for side in [SideId(0), SideId(1)] {
            assert!(log.iter().any(|c| c.side == side && c.by.is_some() && matches!(c.command, Command::Order { .. })));
        }
    }

    #[test]
    fn roman_battle_finishes_deterministically() {
        let a = ai_battle_in(BROOK, 5);
        assert!(a.is_over(), "battle still running at tick {}", a.world.tick);
        assert_eq!(a.ai_rejections, 0);
        let b = ai_battle_in(BROOK, 5);
        assert_eq!(a.world.checksum(), b.world.checksum());
    }

    #[test]
    fn zama_runs_to_completion_with_both_armies() {
        let game = ai_battle_in("zama", 1);
        assert!(game.is_over());
        assert_eq!(game.ai_rejections, 0);
        assert_eq!(game.world.info(SideId(0)).units.len(), 19);
        assert_eq!(game.world.info(SideId(1)).units.len(), 18);
        assert_eq!(game.world.checksum(), ai_battle_in("zama", 1).world.checksum());
    }

    /// Today's battles, fought AI against AI, pinned bit for bit. If this fails, the
    /// battles now play out differently: expected after a change to the rules, the
    /// AI or the data (update the values), a bug after a refactor that should
    /// change nothing.
    #[test]
    fn pinned_battles() {
        let pinned: [(&str, u64, u64); 6] = [
            (RIDGE, 5, 0xca37_7511_68d9_f055),
            (RIDGE, 11, 0xa78a_5f2a_8b45_6564),
            (RIDGE, 21, 0x00a5_57ab_02ee_08ec),
            (BROOK, 5, 0x39fa_73e3_6006_a58d),
            (BROOK, 11, 0x0b83_6a4a_7b7b_22a6),
            (BROOK, 21, 0xa4c1_9c9a_10af_4432),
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
        let mut replay = Game::replay(world);
        let mut log = original.log().iter().peekable();
        loop {
            while let Some(c) = log.next_if(|c| c.tick == replay.world.tick) {
                replay.replay_command(c).unwrap();
            }
            if replay.is_over() || replay.world.tick >= original.world.tick {
                break;
            }
            replay.step();
        }
        assert_eq!(replay.world.checksum(), original.world.checksum());
    }
}
