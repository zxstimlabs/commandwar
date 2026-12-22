//! Modifiers: era rules written as data. Each has conditions and effects; every
//! modifier whose conditions hold multiplies its effects in.
//!
//! ```ron
//! modifiers: {
//!     // Cavalry can't break a formed square, and guns tear into one.
//!     "horse_against_square": (when: (attacker: "mounted", target_formation: "square", attack: Melee),
//!                              power: 0.4, impact: 0.2),
//!     "guns_against_square": (when: (weapon: "cannon", target_formation: "square"), lethality: 2.0),
//! }
//! ```

use std::collections::BTreeMap;

use cw_math::Fx;
use serde::{Deserialize, Deserializer, Serialize};

use crate::weather::GroundNow;
use crate::{Aspect, MoraleState};

/// What kind of blow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Attack {
    Fire,
    Melee,
    Charge,
    Pursuit,
}

/// When a modifier applies. Every condition given must hold. A list holds when any
/// one of its entries does, and a single entry may be written without brackets.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct When {
    /// The kind of blow. Without one the modifier also applies outside fighting,
    /// to the block itself (its speed).
    pub attack: Option<Attack>,
    /// Tags the attacker carries (for speed: the block itself), from its type and
    /// its formation.
    #[serde(deserialize_with = "one_or_many")]
    pub attacker: Vec<String>,
    #[serde(deserialize_with = "one_or_many")]
    pub target: Vec<String>,
    #[serde(deserialize_with = "one_or_many")]
    pub attacker_formation: Vec<String>,
    #[serde(deserialize_with = "one_or_many")]
    pub target_formation: Vec<String>,
    /// Keys of the attacker's weapon. Only fire has a weapon.
    #[serde(deserialize_with = "one_or_many")]
    pub weapon: Vec<String>,
    /// Where the blow lands on the target.
    pub aspect: Option<Aspect>,
    /// Terrain keys under the attacker and under the target.
    #[serde(deserialize_with = "one_or_many")]
    pub attacker_terrain: Vec<String>,
    #[serde(deserialize_with = "one_or_many")]
    pub target_terrain: Vec<String>,
    pub attacker_state: Vec<MoraleState>,
    pub target_state: Vec<MoraleState>,
    /// Centre-to-centre range in metres.
    pub min_range: Option<Fx>,
    pub max_range: Option<Fx>,
    /// The target's side hadn't seen the attacker, and it wasn't already fighting.
    pub surprised: Option<bool>,
    /// The battle's conditions: the weather now (its key and its tags) and any
    /// the scenario names. Any one of them will do.
    #[serde(deserialize_with = "one_or_many")]
    pub conditions: Vec<String>,
    /// Ground covers that lie at least this thick, 0..1: `{ "mud": 0.5 }`.
    pub ground: BTreeMap<String, Fx>,
    /// Ground covers that lie thinner than this.
    pub ground_below: BTreeMap<String, Fx>,
}

/// A rule written as data: conditions, and the quantities it multiplies.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modifier {
    pub when: When,
    /// Casualties per shot.
    #[serde(default = "one")]
    pub lethality: Fx,
    /// Weight in hand-to-hand fighting, and in running down routing men.
    #[serde(default = "one")]
    pub power: Fx,
    /// A charge's shock on contact.
    #[serde(default = "one")]
    pub impact: Fx,
    /// The morale shock the target takes from the blow.
    #[serde(default = "one")]
    pub shock: Fx,
    /// The block's marching and charging speed.
    #[serde(default = "one")]
    pub speed: Fx,
}

/// One party to a blow, as the conditions see it.
#[derive(Clone, Copy, Debug)]
pub struct Party<'a> {
    /// Its type's tags and its formation's.
    pub tags: [&'a [String]; 2],
    pub formation: Option<&'a str>,
    /// The terrain key under it.
    pub terrain: &'a str,
    pub state: MoraleState,
}

impl Party<'_> {
    fn has_any(&self, tags: &[String]) -> bool {
        tags.is_empty() || self.tags.iter().flat_map(|t| t.iter()).any(|t| tags.contains(t))
    }

    fn in_any(&self, formations: &[String]) -> bool {
        formations.is_empty() || self.formation.is_some_and(|f| formations.iter().any(|g| g == f))
    }

    fn on_any(&self, terrain: &[String]) -> bool {
        terrain.is_empty() || terrain.iter().any(|t| t == self.terrain)
    }
}

/// Everything the conditions can test.
#[derive(Clone, Copy, Debug)]
pub struct Situation<'a> {
    /// `None` outside fighting: the block's own speed.
    pub attack: Option<Attack>,
    /// The attacker, or the block itself.
    pub attacker: Party<'a>,
    pub target: Option<Party<'a>>,
    pub weapon: Option<&'a str>,
    pub aspect: Aspect,
    pub range: Fx,
    pub surprised: bool,
    pub conditions: &'a [String],
    /// What lies on the ground.
    pub ground: GroundNow<'a>,
}

/// The product of every matching modifier's effects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Effects {
    pub lethality: Fx,
    pub power: Fx,
    pub impact: Fx,
    pub shock: Fx,
    pub speed: Fx,
}

impl Default for Effects {
    fn default() -> Self {
        Effects { lethality: Fx::ONE, power: Fx::ONE, impact: Fx::ONE, shock: Fx::ONE, speed: Fx::ONE }
    }
}

impl Modifier {
    pub fn applies(&self, s: &Situation) -> bool {
        let w = &self.when;
        let any = |list: &[String], v: &str| list.is_empty() || list.iter().any(|x| x == v);
        let target_ok = match &s.target {
            Some(t) => {
                t.has_any(&w.target)
                    && t.in_any(&w.target_formation)
                    && t.on_any(&w.target_terrain)
                    && (w.target_state.is_empty() || w.target_state.contains(&t.state))
            }
            None => w.target.is_empty() && w.target_formation.is_empty() && w.target_terrain.is_empty(),
        };
        let fighting = s.attack.is_some();
        target_ok
            && (w.attack.is_none() || w.attack == s.attack)
            && s.attacker.has_any(&w.attacker)
            && s.attacker.in_any(&w.attacker_formation)
            && s.attacker.on_any(&w.attacker_terrain)
            && (w.attacker_state.is_empty() || w.attacker_state.contains(&s.attacker.state))
            && (w.weapon.is_empty() || s.weapon.is_some_and(|k| any(&w.weapon, k)))
            && (w.aspect.is_none() || (fighting && w.aspect == Some(s.aspect)))
            && w.min_range.is_none_or(|r| fighting && s.range >= r)
            && w.max_range.is_none_or(|r| fighting && s.range <= r)
            && w.surprised.is_none_or(|v| fighting && v == s.surprised)
            && (w.conditions.is_empty() || w.conditions.iter().any(|c| s.conditions.contains(c)))
            && w.ground.iter().all(|(k, &at_least)| s.ground.level(k) >= at_least)
            && w.ground_below.iter().all(|(k, &below)| s.ground.level(k) < below)
    }
}

/// Multiplies in the effects of every modifier that applies, in order.
pub fn effects(modifiers: &[Modifier], s: &Situation) -> Effects {
    let mut e = Effects::default();
    for m in modifiers.iter().filter(|m| m.applies(s)) {
        e.lethality *= m.lethality;
        e.power *= m.power;
        e.impact *= m.impact;
        e.shock *= m.shock;
        e.speed *= m.speed;
    }
    e
}

fn one() -> Fx {
    Fx::ONE
}

/// A list of strings, or a single one without brackets.
pub(crate) fn one_or_many<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    Ok(match OneOrMany::deserialize(d)? {
        OneOrMany::One(s) => vec![s],
        OneOrMany::Many(v) => v,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tags(t: &[&str]) -> Vec<String> {
        t.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn conditions_must_all_hold() {
        let horse = tags(&["mounted"]);
        let foot = tags(&["foot"]);
        let square = tags(&["square"]);
        let none: Vec<String> = Vec::new();
        let rain = tags(&["rain"]);
        let mud = tags(&["mud"]);
        let attacker = Party { tags: [&horse, &none], formation: None, terrain: "open", state: MoraleState::Steady };
        let target =
            Party { tags: [&foot, &square], formation: Some("square"), terrain: "open", state: MoraleState::Shaken };
        let s = Situation {
            attack: Some(Attack::Melee),
            attacker,
            target: Some(target),
            weapon: None,
            aspect: Aspect::Front,
            range: Fx::from_int(30),
            surprised: false,
            conditions: &rain,
            ground: GroundNow { keys: &mud, levels: &[Fx::ratio(6, 10)] },
        };
        let m = |when: When| Modifier {
            when,
            lethality: Fx::ONE,
            power: Fx::ratio(4, 10),
            impact: Fx::ONE,
            shock: Fx::ONE,
            speed: Fx::ONE,
        };
        let w = |f: fn(&mut When)| {
            let mut w = When::default();
            f(&mut w);
            m(w)
        };
        assert!(w(|_| {}).applies(&s));
        assert!(w(|w| w.attacker = tags(&["mounted", "chariot"])).applies(&s));
        assert!(!w(|w| w.attacker = tags(&["foot"])).applies(&s));
        assert!(w(|w| w.target = tags(&["square"])).applies(&s), "formation tags count");
        assert!(w(|w| w.target_formation = tags(&["square"])).applies(&s));
        assert!(!w(|w| w.attacker_formation = tags(&["square"])).applies(&s));
        assert!(w(|w| w.attack = Some(Attack::Melee)).applies(&s));
        assert!(!w(|w| w.attack = Some(Attack::Fire)).applies(&s));
        assert!(!w(|w| w.weapon = tags(&["cannon"])).applies(&s), "no weapon in melee");
        assert!(w(|w| w.target_state = vec![MoraleState::Shaken]).applies(&s));
        assert!(w(|w| w.max_range = Some(Fx::from_int(40))).applies(&s));
        assert!(!w(|w| w.min_range = Some(Fx::from_int(40))).applies(&s));
        assert!(w(|w| w.conditions = tags(&["rain", "fog"])).applies(&s));
        assert!(!w(|w| w.conditions = tags(&["fog"])).applies(&s));
        assert!(w(|w| w.ground = BTreeMap::from([("mud".to_string(), Fx::ratio(5, 10))])).applies(&s));
        assert!(!w(|w| w.ground = BTreeMap::from([("mud".to_string(), Fx::ratio(7, 10))])).applies(&s));
        assert!(!w(|w| w.ground = BTreeMap::from([("snow".to_string(), Fx::ratio(1, 10))])).applies(&s));
        assert!(w(|w| w.ground_below = BTreeMap::from([("mud".to_string(), Fx::ratio(7, 10))])).applies(&s));
        assert!(!w(|w| w.ground_below = BTreeMap::from([("mud".to_string(), Fx::ratio(6, 10))])).applies(&s));
        assert!(!w(|w| w.surprised = Some(true)).applies(&s));

        let e = effects(&[w(|_| {}), w(|w| w.attack = Some(Attack::Fire))], &s);
        assert_eq!(e.power, Fx::ratio(4, 10));
        assert_eq!(e.lethality, Fx::ONE);
    }

    #[test]
    fn reads_single_entries_and_lists() {
        // As WarSim reads packs: an optional value needs no `Some(..)`.
        let read = |src: &str| {
            ron::Options::default()
                .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
                .from_str::<Modifier>(src)
        };
        let m = read(
            r#"(when: (attacker: "mounted", target: ["foot", "square"], attack: Melee, aspect: Front), power: 0.4)"#,
        )
        .unwrap();
        assert_eq!(m.when.attacker, tags(&["mounted"]));
        assert_eq!(m.when.target, tags(&["foot", "square"]));
        assert_eq!(m.when.attack, Some(Attack::Melee));
        assert_eq!(m.power, Fx::from_f64(0.4));
        assert_eq!(m.shock, Fx::ONE);
        assert!(read(r#"(when: (attackr: "x"))"#).is_err(), "typos are caught");
    }
}
