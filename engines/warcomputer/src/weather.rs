//! Weather, from a few primitives a War Pack combines as its era needs: how far
//! one sees, what builds up on the ground (mud, snow, whatever the pack names)
//! and how fast it fades, how hard troops tire and how well they recover, and
//! interference on signals. Rain, a heat wave, snow, a storm and a dust storm
//! are all data. WarSim keeps the weather and the ground; these are the rules.
//!
//! ```ron
//! ground: {
//!     "mud":  (name: "Mud", fades_per_hour: 0.1, courier: 0.3),
//!     "snow": (name: "Snow", fades_per_hour: 0.02, courier: 0.5),
//! }
//! weather: {
//!     "rain":      (name: "Rain", sight: 0.6, builds: { "mud": 0.4 }, tags: ["wet"]),
//!     "snow":      (name: "Snow", sight: 0.4, builds: { "snow": 0.3 }, fatigue: 1.3, tags: ["cold"]),
//!     "heat_wave": (name: "Heat wave", builds: { "mud": -0.2 }, fatigue: 1.8, recovery: 0.5, tags: ["hot"]),
//!     "fog":       (name: "Fog", sight_limit: 200, tags: ["fog"]),
//! }
//! ```

use std::collections::BTreeMap;

use cw_math::Fx;
use serde::{Deserialize, Serialize};

/// Something that builds up on the ground in some weather and slows whatever
/// crosses it: mud, snow.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GroundDef {
    /// As players read it; the key when left out.
    pub name: String,
    /// How much of it goes each hour, whatever the weather: mud dries, snow
    /// melts. Weather that builds it faster still builds it.
    pub fades_per_hour: Fx,
    /// Share of a messenger's speed it takes away where it lies thickest, 0..1.
    pub courier: Fx,
}

impl GroundDef {
    pub fn problem(&self) -> Option<&'static str> {
        let bad = self.fades_per_hour < Fx::ZERO || self.courier < Fx::ZERO || self.courier >= Fx::ONE;
        bad.then_some("fades_per_hour can't be negative; courier must be at least 0 and below 1")
    }
}

/// A kind of weather.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WeatherDef {
    /// As players read it; the key when left out.
    pub name: String,
    /// Every sight range is multiplied by this.
    pub sight: Fx,
    /// No one sees farther than this, in metres (fog, a blizzard).
    pub sight_limit: Option<Fx>,
    /// How much of each kind of ground cover builds up each hour it lasts, on a
    /// scale where 1 is as thick as it gets. Negative clears it faster: a heat
    /// wave bakes the mud.
    pub builds: BTreeMap<String, Fx>,
    /// Troops marching, running or fighting tire this many times as fast.
    pub fatigue: Fx,
    /// Troops resting recover this many times as fast.
    pub recovery: Fx,
    /// 0..1: interference on signals that travel instantly (radio in a
    /// thunderstorm), as enemy jamming would.
    pub interference: Fx,
    /// For modifiers and triggers to test, with the key: `wet`, `cold`, `wind`.
    pub tags: Vec<String>,
}

impl Default for WeatherDef {
    /// Fair weather: it changes nothing.
    fn default() -> Self {
        WeatherDef {
            name: String::new(),
            sight: Fx::ONE,
            sight_limit: None,
            builds: BTreeMap::new(),
            fatigue: Fx::ONE,
            recovery: Fx::ONE,
            interference: Fx::ZERO,
            tags: Vec::new(),
        }
    }
}

impl WeatherDef {
    /// What's wrong with it, if anything. The ground covers it names are
    /// checked by whoever knows them.
    pub fn problem(&self) -> Option<&'static str> {
        let bad = self.sight <= Fx::ZERO
            || self.sight_limit.is_some_and(|l| l <= Fx::ZERO)
            || self.fatigue < Fx::ZERO
            || self.recovery < Fx::ZERO
            || self.interference < Fx::ZERO
            || self.interference > Fx::ONE;
        bad.then_some(
            "sight and sight_limit must be positive; fatigue and recovery can't be negative; interference must be in \
             0..1",
        )
    }
}

/// What lies on the ground now: how thick each cover lies, 0..1, by key.
#[derive(Clone, Copy, Debug, Default)]
pub struct GroundNow<'a> {
    pub keys: &'a [String],
    pub levels: &'a [Fx],
}

impl GroundNow<'_> {
    /// How thick `key` lies; none when the era has no such cover.
    pub fn level(&self, key: &str) -> Fx {
        self.keys.iter().position(|k| k == key).and_then(|i| self.levels.get(i).copied()).unwrap_or(Fx::ZERO)
    }
}

/// How far one sees in `weather` with eyes that reach `range` in fair weather.
pub fn sight(range: Fx, weather: Option<&WeatherDef>) -> Fx {
    match weather {
        None => range,
        Some(w) => {
            let seen = range * w.sight;
            w.sight_limit.map_or(seen, |l| seen.min(l))
        }
    }
}

/// How far a signal that needs line of sight reaches in `weather`, when it
/// reaches `range` in fair weather (unlimited when `None`).
pub fn signal_reach(range: Option<Fx>, weather: Option<&WeatherDef>) -> Option<Fx> {
    match (range, weather) {
        (_, None) => range,
        (Some(r), Some(w)) => Some(sight(r, Some(w))),
        (None, Some(w)) => w.sight_limit,
    }
}

/// How thick a ground cover lies, 0..1, after `secs` of weather that `builds`
/// it so much an hour, as it `fades` so much an hour.
pub fn build_up(level: Fx, builds: Fx, fades: Fx, secs: Fx) -> Fx {
    (level + (builds - fades) * secs / 3600).clamp01()
}

/// The share of its speed something keeps crossing a ground cover that lies
/// `level` thick and, where thickest, `slows` it by that share.
pub fn slowed(slows: Fx, level: Fx) -> Fx {
    (Fx::ONE - slows * level).clamp01()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fog() -> WeatherDef {
        WeatherDef { sight_limit: Some(Fx::from_int(200)), ..WeatherDef::default() }
    }

    fn rain() -> WeatherDef {
        let builds = BTreeMap::from([("mud".to_string(), Fx::ratio(4, 10))]);
        WeatherDef { sight: Fx::ratio(6, 10), builds, ..WeatherDef::default() }
    }

    /// Equal to within fixed-point rounding.
    #[track_caller]
    fn near(a: Fx, b: Fx) {
        assert!((a - b).abs() < Fx::ratio(1, 1_000_000), "{a} is not {b}");
    }

    #[test]
    fn weather_shortens_sight_and_signals() {
        let range = Fx::from_int(1000);
        assert_eq!(sight(range, None), range);
        near(sight(range, Some(&rain())), Fx::from_int(600));
        assert_eq!(sight(range, Some(&fog())), Fx::from_int(200));
        assert_eq!(sight(Fx::from_int(150), Some(&fog())), Fx::from_int(150), "fog only caps it");
        assert_eq!(signal_reach(None, None), None);
        assert_eq!(signal_reach(None, Some(&rain())), None, "unlimited in the rain");
        assert_eq!(signal_reach(None, Some(&fog())), Some(Fx::from_int(200)));
        assert_eq!(signal_reach(Some(range), Some(&fog())), Some(Fx::from_int(200)));
    }

    #[test]
    fn ground_cover_builds_up_and_fades() {
        let (rain, dries, hour) = (Fx::ratio(4, 10), Fx::ratio(1, 10), Fx::from_int(3600));
        let wet = build_up(Fx::ZERO, rain, dries, hour);
        near(wet, Fx::ratio(3, 10));
        near(build_up(wet, Fx::ZERO, dries, hour), Fx::ratio(2, 10));
        near(build_up(wet, -Fx::ratio(2, 10), dries, hour), Fx::ZERO);
        assert_eq!(build_up(Fx::ZERO, Fx::ZERO, dries, hour), Fx::ZERO, "never less than none");
        assert_eq!(build_up(Fx::ONE, rain, dries, hour), Fx::ONE, "nor more than all");
        // A second at a time comes to the same, to within rounding.
        let mut level = Fx::ZERO;
        for _ in 0..3600 {
            level = build_up(level, rain, dries, Fx::ONE);
        }
        assert!((level - wet).abs() < Fx::ratio(1, 10_000), "{level}");
    }

    #[test]
    fn cover_slows_with_how_thick_it_lies() {
        let ploughed = Fx::ratio(5, 10);
        assert_eq!(slowed(ploughed, Fx::ZERO), Fx::ONE);
        near(slowed(ploughed, Fx::ONE), Fx::ratio(5, 10));
        near(slowed(ploughed, Fx::ratio(1, 2)), Fx::ratio(75, 100));
    }

    #[test]
    fn weather_and_ground_must_make_sense() {
        assert!(rain().problem().is_none());
        assert!(WeatherDef { sight: Fx::ZERO, ..rain() }.problem().is_some());
        assert!(WeatherDef { sight_limit: Some(Fx::ZERO), ..rain() }.problem().is_some());
        assert!(WeatherDef { interference: Fx::from_int(2), ..rain() }.problem().is_some());
        assert!(GroundDef { courier: Fx::ONE, ..GroundDef::default() }.problem().is_some());
        assert!(GroundDef { fades_per_hour: -Fx::ONE, ..GroundDef::default() }.problem().is_some());
    }
}
