//! Links: how orders, reports and signals travel. A War Pack's `links` section
//! defines them; WarSim measures each route and asks [`transmit`] what happens.
//!
//! ```ron
//! links: {
//!     "runner":  (speed: 3, base_delay: 10, capture_risk: 0.3),
//!     "courier": (speed: 6, base_delay: 20, capture_risk: 0.2),
//!     "flags":   (instant: true, base_delay: 5, range: 1500, needs_line_of_sight: true),
//!     "radio":   (instant: true, base_delay: 3, range: 15000, jam_resist: 0.2),
//! }
//! ```

use cw_math::{Fx, Rng};
use serde::{Deserialize, Serialize};

/// One way of sending a message.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LinkDef {
    /// As players read it; the key when left out.
    pub name: String,
    /// A messenger's speed in m/s. Ignored by instant links.
    pub speed: Fx,
    /// Seconds to write, encode or hand over a message before it goes.
    pub base_delay: Fx,
    /// Signals, wires and radio: no messenger crosses the ground, so distance
    /// adds no time and nothing can be captured.
    pub instant: bool,
    /// How far it reaches, in metres; unlimited when left out.
    pub range: Option<Fx>,
    /// Flags, lamps and heliographs: the two ends must see each other.
    pub needs_line_of_sight: bool,
    /// Chance that a messenger whose whole route runs near the enemy is taken.
    pub capture_risk: Fx,
    /// A captured message can be read by the enemy.
    pub readable: bool,
    /// 0..1: the share of jamming it shrugs off. Only instant links can be
    /// jammed; a messenger rides through.
    pub jam_resist: Fx,
}

impl Default for LinkDef {
    /// A mounted messenger.
    fn default() -> Self {
        LinkDef {
            name: String::new(),
            speed: Fx::from_int(6),
            base_delay: Fx::from_int(20),
            instant: false,
            range: None,
            needs_line_of_sight: false,
            capture_risk: Fx::ZERO,
            readable: true,
            jam_resist: Fx::ZERO,
        }
    }
}

/// What WarSim measures about one message's route.
#[derive(Clone, Copy, Debug)]
pub struct Route {
    pub distance: Fx,
    /// The two ends can see each other. Measured only for links that need it.
    pub line_of_sight: bool,
    /// 0..1: the share of the route that runs near the enemy. Measured only for
    /// links that can be captured.
    pub exposure: Fx,
    /// 0..1: the strongest enemy jamming at either end, or the weather's
    /// interference if worse.
    pub jamming: Fx,
    /// The share of its speed a messenger keeps on the way: mud and snow slow
    /// it. 1 on good going.
    pub going: Fx,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transmission {
    /// On its way; it arrives after `secs` unless `captured` on the road.
    Sent {
        secs: u32,
        captured: bool,
    },
    OutOfRange,
    NoLineOfSight,
    Jammed,
}

/// Whole seconds for a message to travel `distance` metres over `link`, counting
/// the base delay, with its messenger keeping `going` of its speed. At least one
/// second.
pub fn travel_secs(link: &LinkDef, distance: Fx, going: Fx) -> u32 {
    let secs = if link.instant { link.base_delay } else { link.base_delay + distance / (link.speed * going) };
    (secs.floor_int() + i64::from(!secs.fract().is_zero())).clamp(1, i64::from(u32::MAX / 2)) as u32
}

/// Decides one transmission. Draws from `rng` only when a roll can matter, so
/// links without risks leave the battle's random stream untouched.
pub fn transmit(link: &LinkDef, route: &Route, rng: &mut Rng) -> Transmission {
    if link.range.is_some_and(|r| route.distance > r) {
        return Transmission::OutOfRange;
    }
    if link.needs_line_of_sight && !route.line_of_sight {
        return Transmission::NoLineOfSight;
    }
    let jam = if link.instant { route.jamming * (Fx::ONE - link.jam_resist).clamp01() } else { Fx::ZERO };
    if jam > Fx::ZERO && rng.chance(jam) {
        return Transmission::Jammed;
    }
    let risk = if link.instant { Fx::ZERO } else { link.capture_risk * route.exposure };
    let captured = risk > Fx::ZERO && rng.chance(risk);
    Transmission::Sent { secs: travel_secs(link, route.distance, route.going), captured }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(distance: i64) -> Route {
        Route {
            distance: Fx::from_int(distance),
            line_of_sight: true,
            exposure: Fx::ZERO,
            jamming: Fx::ZERO,
            going: Fx::ONE,
        }
    }

    #[test]
    fn messengers_ride_and_signals_do_not() {
        let courier = LinkDef::default();
        assert_eq!(travel_secs(&courier, Fx::ZERO, Fx::ONE), 20);
        assert_eq!(travel_secs(&courier, Fx::from_int(600), Fx::ONE), 120);
        assert_eq!(travel_secs(&courier, Fx::from_int(601), Fx::ONE), 121);
        let flags = LinkDef { instant: true, base_delay: Fx::from_int(5), ..LinkDef::default() };
        assert_eq!(travel_secs(&flags, Fx::from_int(5000), Fx::ONE), 5);
        let wire = LinkDef { instant: true, base_delay: Fx::ZERO, ..LinkDef::default() };
        assert_eq!(travel_secs(&wire, Fx::ZERO, Fx::ONE), 1, "at least a second");
        // Through mud at half speed, the ride takes twice as long.
        assert_eq!(travel_secs(&courier, Fx::from_int(600), Fx::ratio(1, 2)), 220);
        assert_eq!(travel_secs(&flags, Fx::from_int(5000), Fx::ratio(1, 2)), 5, "signals don't ride");
    }

    #[test]
    fn range_sight_jamming_and_capture() {
        let mut rng = Rng::new(1, 0);
        let before = rng.clone().next_u32();
        let flags =
            LinkDef { instant: true, range: Some(Fx::from_int(1500)), needs_line_of_sight: true, ..LinkDef::default() };
        assert_eq!(transmit(&flags, &route(2000), &mut rng), Transmission::OutOfRange);
        assert_eq!(
            transmit(&flags, &Route { line_of_sight: false, ..route(1000) }, &mut rng),
            Transmission::NoLineOfSight
        );
        assert!(matches!(transmit(&flags, &route(1000), &mut rng), Transmission::Sent { captured: false, .. }));
        assert_eq!(rng.clone().next_u32(), before, "no risks, no rolls");

        let radio = LinkDef { instant: true, ..LinkDef::default() };
        let jammed = Route { jamming: Fx::ONE, ..route(1000) };
        assert_eq!(transmit(&radio, &jammed, &mut rng), Transmission::Jammed);
        let hardened = LinkDef { jam_resist: Fx::ONE, ..radio };
        assert!(matches!(transmit(&hardened, &jammed, &mut rng), Transmission::Sent { .. }));
        assert!(
            matches!(transmit(&LinkDef::default(), &jammed, &mut rng), Transmission::Sent { .. }),
            "riders aren't jammed"
        );

        let runner = LinkDef { capture_risk: Fx::ONE, ..LinkDef::default() };
        let through_enemy = Route { exposure: Fx::ONE, ..route(1000) };
        assert!(matches!(transmit(&runner, &through_enemy, &mut rng), Transmission::Sent { captured: true, .. }));
        assert!(matches!(transmit(&runner, &route(1000), &mut rng), Transmission::Sent { captured: false, .. }));
    }
}
