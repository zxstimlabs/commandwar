use cw_math::Fx;
use serde::{Deserialize, Serialize};

/// A weapon as WarComputer sees it. War Packs define these: a pike, a musket, a
/// rifle and a machine gun differ only in their numbers.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WeaponProfile {
    pub name: String,
    /// Shots per firing element per minute.
    pub rate_per_min: Fx,
    /// Men per firing element: 1 for small arms, the crew size for a gun.
    #[serde(default = "one")]
    pub men_per_shooter: Fx,
    /// `(range in metres, expected casualties per shot)`, sorted by range and
    /// interpolated linearly. Beyond the last point the weapon cannot hit.
    /// Values above 1 are allowed (canister at close range).
    pub lethality: Vec<(Fx, Fx)>,
    /// Multiplies the morale shock of casualties this weapon causes. Artillery
    /// frightens more than musketry for the same losses.
    #[serde(default = "one")]
    pub shock: Fx,
    /// Shots each man carries; none means effectively unlimited for one battle.
    #[serde(default)]
    pub ammo: Option<Fx>,
    /// Can be used while advancing (javelins and pila thrown on the run).
    #[serde(default)]
    pub on_the_move: bool,
    /// Share of the target's armour this weapon ignores, 0..1.
    #[serde(default)]
    pub penetration: Fx,
}

impl WeaponProfile {
    pub fn max_range(&self) -> Fx {
        self.lethality.last().map_or(Fx::ZERO, |p| p.0)
    }

    /// Expected casualties per shot at `range`.
    pub fn lethality_at(&self, range: Fx) -> Fx {
        let pts = &self.lethality;
        match pts.first() {
            None => return Fx::ZERO,
            Some(&(r0, v0)) if range <= r0 => return v0,
            _ => {}
        }
        for w in pts.windows(2) {
            let (r0, v0) = w[0];
            let (r1, v1) = w[1];
            if range <= r1 {
                let span = r1 - r0;
                if span.is_zero() {
                    return v1;
                }
                return v0.lerp(v1, (range - r0) / span);
            }
        }
        Fx::ZERO
    }
}

/// Every rule WarComputer applies: a War Pack's `rules` section. Every field has a
/// default, so a pack lists only what its era changes.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    pub combat: CombatRules,
    pub elevation: ElevationRules,
    pub morale: MoraleRules,
    pub cohesion: CohesionRules,
    pub movement: MovementRules,
    pub command: CommandRules,
    pub intel: IntelRules,
    pub outcome: OutcomeRules,
}

/// Fire, melee, charges and pursuit.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CombatRules {
    /// Share of casualties killed outright; the rest are wounded.
    pub killed_ratio: Fx,
    /// Casualties inflicted per man per minute in melee at melee value 1.0.
    pub melee_rate_per_min: Fx,
    /// Men caught per pursuing man per minute (times the pursuer's `pursuit`) when
    /// running down a routing unit.
    pub pursuit_rate_per_min: Fx,
    /// Share of men caught in pursuit who are killed; the rest are taken prisoner.
    /// Ancient pursuits were slaughters; later armies took prisoners.
    pub pursuit_killed_ratio: Fx,
    /// Morale shock multiplier for melee casualties (cold steel frightens more than
    /// the same losses to musketry).
    pub melee_shock: Fx,
    /// Damage and shock multipliers for hits on a unit's flank or rear.
    pub flank_mult: Fx,
    pub rear_mult: Fx,
    /// Gap in metres between two blocks' footprints (their formation's frontage
    /// and depth, turned to their facing) within which they fight hand to hand.
    pub melee_gap: Fx,
    /// Gap from its target's footprint at which a unit breaks into a charge,
    /// unless its type says otherwise.
    pub charge_distance: Fx,
    /// How far one span of fighting strays from the expected result: casualties
    /// land evenly between (1 − this) and (1 + this) times the expectation.
    pub randomness: Fx,
    /// Share of terrain cover that still protects in hand-to-hand fighting.
    pub melee_cover: Fx,
    /// How much firepower counts against melee value in `odds::power`: one man's
    /// expected casualties per minute at 100 m, times this, adds to his melee value.
    pub power_fire_weight: Fx,
}

impl Default for CombatRules {
    fn default() -> Self {
        CombatRules {
            killed_ratio: Fx::ratio(1, 4),
            melee_rate_per_min: Fx::ratio(3, 100),
            pursuit_rate_per_min: Fx::ratio(2, 100),
            pursuit_killed_ratio: Fx::ZERO,
            melee_shock: Fx::ratio(15, 10),
            flank_mult: Fx::ratio(16, 10),
            rear_mult: Fx::ratio(22, 10),
            melee_gap: Fx::from_int(5),
            charge_distance: Fx::from_int(150),
            randomness: Fx::HALF,
            melee_cover: Fx::HALF,
            power_fire_weight: Fx::from_int(25),
        }
    }
}

/// How height differences change combat. "Per 10 m" values scale with the height
/// difference and are capped by `max_effect`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ElevationRules {
    /// Lethality bonus for firing downhill (penalty uphill), per 10 m of height.
    pub fire_per_10m: Fx,
    /// Charge impact and melee power change per 10 m (attacking downhill is stronger).
    pub melee_per_10m: Fx,
    /// Shock reduction for a defender on higher ground, per 10 m.
    pub resolve_per_10m: Fx,
    /// Cap on any single elevation effect, as a fraction (0.3 means ±30 %).
    pub max_effect: Fx,
}

impl Default for ElevationRules {
    fn default() -> Self {
        ElevationRules {
            fire_per_10m: Fx::ratio(6, 100),
            melee_per_10m: Fx::ratio(10, 100),
            resolve_per_10m: Fx::ratio(5, 100),
            max_effect: Fx::ratio(3, 10),
        }
    }
}

impl ElevationRules {
    /// `1 + per_10m * height_diff / 10`, capped to `1 ± max_effect`.
    pub fn factor(&self, per_10m: Fx, height_diff: Fx) -> Fx {
        let effect = (per_10m * height_diff / 10).clamp(-self.max_effect, self.max_effect);
        Fx::ONE + effect
    }
}

/// Morale thresholds and dynamics. Morale is 0..1; each unit starts at its type's
/// `morale` and can recover up to it.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MoraleRules {
    /// Below this a unit is Shaken: it fights less well.
    pub shaken_below: Fx,
    /// Below this a unit Wavers: it fights badly and refuses to advance.
    pub wavering_below: Fx,
    /// Below this a unit Routs: it runs and takes no orders.
    pub rout_below: Fx,
    /// A routing unit rallies once morale recovers above this.
    pub rally_above: Fx,
    /// How well a Shaken and a Wavering unit fight, as a share of a Steady one.
    pub shaken_effect: Fx,
    pub wavering_effect: Fx,
    /// Morale lost per 1 % of current strength lost.
    pub loss_shock: Fx,
    /// Shock multiplier for the least trained troops (discipline 0) and the best
    /// (discipline 1), in between for the rest.
    pub untrained_shock: Fx,
    pub trained_shock: Fx,
    /// Morale regained per minute when not under fire.
    pub recovery_per_min: Fx,
    /// Recovery multiplier within `leader_radius` of the army's general.
    pub leader_recovery_mult: Fx,
    pub leader_radius: Fx,
    /// Shock reduction (0..1) for a unit with friendly units within `support_radius`.
    pub support_reduction: Fx,
    pub support_radius: Fx,
    /// One-off shock to friendly units within `support_radius` when a unit routs.
    pub rout_contagion: Fx,
    /// Seconds without being hit before a unit counts as no longer under fire.
    pub calm_after_secs: Fx,
    /// A routing unit can't rally while a fighting enemy is this close, in metres,
    /// and flees away from any enemy within twice this.
    pub safe_distance: Fx,
    /// Each time a unit routs, the morale it can recover to drops by this share of
    /// its starting morale. Units that have broken once are brittle.
    pub rout_cap_loss: Fx,
}

impl Default for MoraleRules {
    fn default() -> Self {
        MoraleRules {
            shaken_below: Fx::ratio(6, 10),
            wavering_below: Fx::ratio(4, 10),
            rout_below: Fx::ratio(25, 100),
            rally_above: Fx::ratio(5, 10),
            shaken_effect: Fx::ratio(8, 10),
            wavering_effect: Fx::ratio(55, 100),
            loss_shock: Fx::ratio(25, 1000),
            untrained_shock: Fx::ratio(13, 10),
            trained_shock: Fx::ratio(7, 10),
            recovery_per_min: Fx::ratio(4, 100),
            leader_recovery_mult: Fx::from_int(2),
            leader_radius: Fx::from_int(600),
            support_reduction: Fx::ratio(25, 100),
            support_radius: Fx::from_int(300),
            rout_contagion: Fx::ratio(8, 100),
            calm_after_secs: Fx::from_int(30),
            safe_distance: Fx::from_int(400),
            rout_cap_loss: Fx::ratio(15, 100),
        }
    }
}

/// Disorder, fatigue and surprise. Every number defaults to zero: a pack that
/// leaves them out fights without them.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CohesionRules {
    /// Disorder (0..1) a unit takes on while it marches or runs, and when it takes
    /// up a new formation.
    pub marching_disorder: Fx,
    pub forming_disorder: Fx,
    /// Disorder it sheds per minute once it stops.
    pub reorder_per_min: Fx,
    /// At full disorder: the share of its fire and of its melee weight it loses,
    /// and how much more morale shock it takes (0.5 is half as much again).
    pub disorder_fire: Fx,
    pub disorder_melee: Fx,
    pub disorder_shock: Fx,
    /// Fatigue (0..1) gained per minute marching, running (charging or fleeing)
    /// and fighting hand to hand.
    pub march_fatigue_per_min: Fx,
    pub run_fatigue_per_min: Fx,
    pub fight_fatigue_per_min: Fx,
    /// Fatigue shed per minute standing out of the fight.
    pub rest_per_min: Fx,
    /// At full fatigue: the share of its speed and of its fighting power it loses.
    pub fatigue_speed: Fx,
    pub fatigue_fight: Fx,
    /// Morale shock (for troops of average discipline) when an enemy they hadn't
    /// seen falls on them while they weren't already under fire.
    pub surprise_shock: Fx,
}

/// How fast units move over the ground.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MovementRules {
    /// Keep formed fronts aligned when closing and choosing attack lanes.
    pub keep_ranks: bool,
    /// Routing troops run this much faster than they march (or charge, if faster).
    pub rout_speed: Fx,
    /// Uphill slows units: speed × (1 − grade × this), at most −`max_climb_penalty`.
    pub climb_penalty: Fx,
    pub max_climb_penalty: Fx,
    /// Tags of units that can't catch running men: they give up a routing target
    /// that gets `give_up_distance` metres ahead.
    pub give_up_pursuit: Vec<String>,
    pub give_up_distance: Fx,
}

impl Default for MovementRules {
    fn default() -> Self {
        MovementRules {
            keep_ranks: false,
            rout_speed: Fx::ratio(13, 10),
            climb_penalty: Fx::from_int(4),
            max_climb_penalty: Fx::ratio(6, 10),
            give_up_pursuit: Vec::new(),
            give_up_distance: Fx::from_int(100),
        }
    }
}

/// The general and the messengers who carry orders.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CommandRules {
    /// Keys of the `links` the general sends by, in order of preference, for
    /// blocks whose type lists none. Every link in key order when left out.
    pub links: Vec<String>,
    /// A messenger passing within this many metres of an enemy block risks
    /// capture (see `LinkDef::capture_risk`).
    pub capture_distance: Fx,
    /// Seconds between a block's routine reports to its general.
    pub report_every: Fx,
    /// Seconds a block waits after a report before sending another with news:
    /// orders received, a change of heart, a new enemy in sight.
    pub report_gap: Fx,
    /// How fast a general rides about the field, in m/s.
    pub general_speed: Fx,
    /// How far the general can see, in metres: by eye, or with a telescope.
    pub general_sight: Fx,
    /// Eye height of a mounted general, in metres.
    pub general_eye: Fx,
}

impl Default for CommandRules {
    fn default() -> Self {
        CommandRules {
            links: Vec::new(),
            capture_distance: Fx::from_int(300),
            report_every: Fx::from_int(120),
            report_gap: Fx::from_int(20),
            general_speed: Fx::from_int(4),
            general_sight: Fx::from_int(1500),
            general_eye: Fx::from_int(3),
        }
    }
}

/// How well sightings are judged, and how they age (see `intel`).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct IntelRules {
    /// Share of the distance an unskilled observer misjudges a position by, at
    /// the limit of its sight.
    pub position_error: Fx,
    /// Share of a block's strength an unskilled observer can be off by, each way,
    /// at the limit of its sight.
    pub strength_error: Fx,
    /// How unsure an unskilled observer is of the type at the limit of its sight.
    pub type_error: Fx,
    /// How fast an unconfirmed sighting's area of uncertainty grows, in m/s.
    pub drift: Fx,
    /// Seconds before an unconfirmed sighting becomes a lost contact.
    pub lost_after: Fx,
    /// The general's skill as an observer, 0..1. Block types have `scouting`.
    pub general_skill: Fx,
    /// How clear a sighting must be to tell one block from its neighbours: the
    /// most `blur` it may have (see `intel`). 1, the default, tells every
    /// sighting apart. At 0.3 an unskilled observer tells blocks apart within
    /// three tenths of its sight, a scout further. Fainter sightings see only a
    /// group, which can't be attacked until someone tells its blocks apart.
    pub resolve: Fx,
    /// Blocks not told apart that stand within this many metres of each other
    /// are seen as one group.
    pub group_gap: Fx,
}

impl Default for IntelRules {
    fn default() -> Self {
        IntelRules {
            position_error: Fx::ratio(1, 10),
            strength_error: Fx::ratio(4, 10),
            type_error: Fx::HALF,
            drift: Fx::HALF,
            lost_after: Fx::from_int(600),
            general_skill: Fx::ratio(6, 10),
            resolve: Fx::ONE,
            group_gap: Fx::from_int(300),
        }
    }
}

/// When a unit or an army is finished, and who wins.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OutcomeRules {
    /// An army quits the field when its fighting units hold less than this share
    /// of its starting strength.
    pub army_breaks_below: Fx,
    /// A unit with less than this share of its men left can no longer fight as one.
    pub shattered_below: Fx,
    /// When time runs out, the side keeping the largest share of its men in
    /// fighting units wins, unless the next is within this share of it.
    pub points_margin: Fx,
}

impl Default for OutcomeRules {
    fn default() -> Self {
        OutcomeRules {
            army_breaks_below: Fx::ratio(4, 10),
            shattered_below: Fx::ratio(1, 5),
            points_margin: Fx::ratio(5, 100),
        }
    }
}

fn one() -> Fx {
    Fx::ONE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn musket() -> WeaponProfile {
        WeaponProfile {
            name: "musket".into(),
            rate_per_min: Fx::from_int(2),
            men_per_shooter: Fx::ONE,
            lethality: vec![
                (Fx::ZERO, Fx::ratio(6, 100)),
                (Fx::from_int(100), Fx::ratio(2, 100)),
                (Fx::from_int(200), Fx::ratio(1, 200)),
            ],
            shock: Fx::ONE,
            ammo: None,
            on_the_move: false,
            penetration: Fx::ZERO,
        }
    }

    #[test]
    fn lethality_curve() {
        let w = musket();
        assert_eq!(w.max_range(), Fx::from_int(200));
        assert_eq!(w.lethality_at(Fx::ZERO), Fx::ratio(6, 100));
        assert_eq!(w.lethality_at(Fx::from_int(50)), Fx::ratio(4, 100));
        assert_eq!(w.lethality_at(Fx::from_int(100)), Fx::ratio(2, 100));
        assert_eq!(w.lethality_at(Fx::from_int(201)), Fx::ZERO);
    }

    #[test]
    fn elevation_factor_is_capped() {
        let e = ElevationRules::default();
        assert_eq!(e.factor(e.fire_per_10m, Fx::from_int(10)), Fx::ONE + e.fire_per_10m);
        assert_eq!(e.factor(e.fire_per_10m, Fx::from_int(500)), Fx::ONE + e.max_effect);
        assert_eq!(e.factor(e.fire_per_10m, Fx::from_int(-500)), Fx::ONE - e.max_effect);
    }
}
