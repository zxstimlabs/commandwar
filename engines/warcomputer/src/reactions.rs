//! Reactions: era rules written as data that react, once, to something that
//! happens in the battle. Modifiers change a calculation while their conditions
//! hold; a reaction changes blocks when its event comes.
//!
//! ```ron
//! reactions: {
//!     // "La Garde recule!": the Guard falling back shakes the whole army.
//!     "the_guard_recoils": (on: Routs, subject: "guard",
//!                           effects: [(to: Friends, within: 3000, morale: -0.25)]),
//!     // Rain on the march: wet clothes and heavy feet.
//!     "soaked": (on: WeatherTurns, weather: "wet", effects: [(to: Blocks, fatigue: 0.1)]),
//! }
//! ```
//!
//! WarSim says what happened and where everyone stands; these decide who is
//! touched and how.

use cw_math::Fx;
use serde::{Deserialize, Serialize};

use crate::modifiers::one_or_many;

/// What a reaction reacts to. The first set is small on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum On {
    /// A block starts to rout. It is the subject.
    Routs,
    /// A block charges home. It is the subject; the block charged is the target.
    Charges,
    /// A block is lost to the battle: shattered, or fled the field.
    Lost,
    /// The weather changes. There is no subject.
    WeatherTurns,
}

impl On {
    /// Whether the event happens to a block.
    pub fn has_subject(self) -> bool {
        self != On::WeatherTurns
    }
}

/// Who an effect reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum To {
    /// The block it happened to.
    Subject,
    /// The block charged.
    Target,
    /// The subject's own side, the subject aside.
    Friends,
    /// Every side but the subject's.
    Enemies,
    /// Every block in the battle.
    Blocks,
}

/// One change a reaction makes to the blocks it reaches. Each quantity is added,
/// and held within 0..1.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effect {
    pub to: To,
    /// Only blocks carrying one of these tags (their type's or formation's).
    #[serde(default, deserialize_with = "one_or_many")]
    pub tags: Vec<String>,
    /// Only blocks within this many metres of the subject, centre to centre.
    #[serde(default)]
    pub within: Option<Fx>,
    #[serde(default)]
    pub morale: Fx,
    #[serde(default)]
    pub disorder: Fx,
    #[serde(default)]
    pub fatigue: Fx,
}

/// A rule that reacts to an event.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reaction {
    pub on: On,
    /// Only when the block it happened to carries one of these tags.
    #[serde(default, deserialize_with = "one_or_many")]
    pub subject: Vec<String>,
    /// For a charge: only when the block charged carries one of these tags.
    #[serde(default, deserialize_with = "one_or_many")]
    pub target: Vec<String>,
    /// For a change of weather: only when the new weather has one of these keys
    /// or tags.
    #[serde(default, deserialize_with = "one_or_many")]
    pub weather: Vec<String>,
    pub effects: Vec<Effect>,
}

/// What happened, as reactions see it.
#[derive(Clone, Copy, Debug)]
pub struct Happening<'a> {
    pub on: On,
    /// The tags of the block it happened to (its type's and its formation's).
    pub subject: [&'a [String]; 2],
    /// The tags of the block charged.
    pub target: [&'a [String]; 2],
    /// The new weather's key and tags.
    pub weather: [&'a [String]; 2],
}

/// How a block stands to the event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Subject,
    Target,
    Friend,
    Enemy,
}

fn any_of(wanted: &[String], have: [&[String]; 2]) -> bool {
    wanted.is_empty() || have.iter().flat_map(|h| h.iter()).any(|t| wanted.contains(t))
}

impl Reaction {
    /// Whether it reacts to `h`.
    pub fn reacts_to(&self, h: &Happening) -> bool {
        self.on == h.on && any_of(&self.subject, h.subject) && any_of(&self.target, h.target) && {
            self.weather.is_empty() || any_of(&self.weather, h.weather)
        }
    }

    /// What's wrong with it, if anything. The tags and weather it names are
    /// checked by whoever knows them.
    pub fn problem(&self) -> Option<String> {
        let subjectless = !self.on.has_subject();
        if subjectless && !self.subject.is_empty() {
            return Some(format!("{:?} happens to no block, so it has no subject", self.on));
        }
        if self.on != On::Charges && !self.target.is_empty() {
            return Some("only a charge has a target".into());
        }
        if self.on != On::WeatherTurns && !self.weather.is_empty() {
            return Some("only a change of weather has weather to test".into());
        }
        let in_range = |v: Fx| v >= -Fx::ONE && v <= Fx::ONE;
        for e in &self.effects {
            if subjectless && (e.within.is_some() || matches!(e.to, To::Subject | To::Friends | To::Enemies)) {
                return Some(format!(
                    "{:?} has no subject: its effects can only go to Blocks, without within",
                    self.on
                ));
            }
            if e.to == To::Target && self.on != On::Charges {
                return Some("only a charge has a target".into());
            }
            if e.within.is_some_and(|w| w < Fx::ZERO) {
                return Some("within can't be negative".into());
            }
            if !in_range(e.morale) || !in_range(e.disorder) || !in_range(e.fatigue) {
                return Some("morale, disorder and fatigue must be in -1..1".into());
            }
        }
        None
    }
}

impl Effect {
    /// Whether it reaches a block that stands as `relation` to the event, carries
    /// `tags` and stands `distance` from the subject.
    pub fn reaches(&self, relation: Relation, tags: [&[String]; 2], distance: Fx) -> bool {
        let who = match self.to {
            To::Subject => relation == Relation::Subject,
            To::Target => relation == Relation::Target,
            To::Friends => relation == Relation::Friend,
            To::Enemies => matches!(relation, Relation::Enemy | Relation::Target),
            To::Blocks => true,
        };
        who && any_of(&self.tags, tags) && self.within.is_none_or(|w| distance <= w)
    }

    /// A block's morale, disorder and fatigue after the effect. Morale never
    /// rises above `cap`, the most the block can have.
    pub fn apply(&self, morale: Fx, disorder: Fx, fatigue: Fx, cap: Fx) -> (Fx, Fx, Fx) {
        // Never lifted past its cap, nor cut down to it by a lift.
        let top = cap.clamp01().max(morale.min(Fx::ONE));
        (
            (morale + self.morale).clamp(Fx::ZERO, top),
            (disorder + self.disorder).clamp01(),
            (fatigue + self.fatigue).clamp01(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| s.to_string()).collect()
    }

    /// Read as War Packs are: `within: 3000` needs no `Some`.
    fn parse<T: serde::de::DeserializeOwned>(src: &str) -> T {
        ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
            .from_str(src)
            .unwrap()
    }

    fn read(src: &str) -> Reaction {
        parse(src)
    }

    #[test]
    fn a_reaction_reacts_to_its_event_and_tags() {
        let guard = tags(&["guard", "foot"]);
        let none: Vec<String> = Vec::new();
        let recoils = read(r#"(on: Routs, subject: "guard", effects: [(to: Friends, within: 3000, morale: -0.25)])"#);
        let h = Happening { on: On::Routs, subject: [&guard, &none], target: [&none, &none], weather: [&none, &none] };
        assert!(recoils.reacts_to(&h));
        assert!(!recoils.reacts_to(&Happening { on: On::Lost, ..h }));
        let line = tags(&["foot"]);
        assert!(!recoils.reacts_to(&Happening { subject: [&line, &none], ..h }));

        let rain = (tags(&["rain"]), tags(&["wet"]));
        let soaked = read(r#"(on: WeatherTurns, weather: "wet", effects: [(to: Blocks, fatigue: 0.1)])"#);
        let turn = Happening {
            on: On::WeatherTurns,
            subject: [&none, &none],
            target: [&none, &none],
            weather: [&rain.0, &rain.1],
        };
        assert!(soaked.reacts_to(&turn));
        let fog = tags(&["fog"]);
        assert!(!soaked.reacts_to(&Happening { weather: [&fog, &none], ..turn }));
    }

    #[test]
    fn an_effect_reaches_whom_it_names_within_its_distance() {
        let foot = tags(&["foot"]);
        let none: Vec<String> = Vec::new();
        let e: Effect = parse(r#"(to: Friends, tags: "foot", within: 3000, morale: -0.25)"#);
        assert!(e.reaches(Relation::Friend, [&foot, &none], Fx::from_int(2000)));
        assert!(!e.reaches(Relation::Friend, [&foot, &none], Fx::from_int(4000)));
        assert!(!e.reaches(Relation::Enemy, [&foot, &none], Fx::from_int(100)));
        assert!(!e.reaches(Relation::Subject, [&foot, &none], Fx::ZERO), "friends leave the subject out");
        assert!(!e.reaches(Relation::Friend, [&none, &none], Fx::from_int(100)), "only foot");
        let all: Effect = parse("(to: Enemies)");
        assert!(all.reaches(Relation::Target, [&none, &none], Fx::from_int(9999)), "the target is an enemy");
    }

    #[test]
    fn effects_add_and_stay_within_bounds() {
        let e: Effect = parse("(to: Blocks, morale: -0.25, disorder: 0.5, fatigue: 0.75)");
        let half = Fx::ratio(1, 2);
        assert_eq!(e.apply(half, half, half, Fx::ONE), (Fx::ratio(1, 4), Fx::ONE, Fx::ONE));
        assert_eq!(e.apply(Fx::ratio(1, 10), Fx::ZERO, Fx::ZERO, Fx::ONE).0, Fx::ZERO);
        let lift: Effect = parse("(to: Blocks, morale: 0.5)");
        assert_eq!(
            lift.apply(half, Fx::ZERO, Fx::ZERO, Fx::ratio(6, 10)).0,
            Fx::ratio(6, 10),
            "no higher than its cap"
        );
    }

    #[test]
    fn a_reaction_must_make_sense() {
        let bad = |src: &str| read(src).problem().unwrap_or_default();
        assert!(read("(on: Routs, effects: [(to: Friends, within: 500, morale: -0.1)])").problem().is_none());
        assert!(bad(r#"(on: WeatherTurns, subject: "guard", effects: [])"#).contains("no subject"));
        assert!(bad("(on: WeatherTurns, effects: [(to: Friends, morale: -0.1)])").contains("only go to Blocks"));
        assert!(bad("(on: Routs, effects: [(to: Target, morale: -0.1)])").contains("only a charge"));
        assert!(bad(r#"(on: Lost, weather: "wet", effects: [])"#).contains("only a change of weather"));
        assert!(bad("(on: Routs, effects: [(to: Blocks, morale: -2)])").contains("-1..1"));
    }
}
