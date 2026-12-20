use serde::{Deserialize, Serialize};
use warcomputer::MoraleState;

use crate::data::LinkId;
use crate::world::{Gone, SideId, UnitId};

/// Something worth telling the players about. Front-ends turn these into the
/// battle log, sounds and highlights; the sim itself never reads them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum Event {
    SideReady {
        side: SideId,
    },
    BattleStarted,
    /// A message went out; `eta` is its travel time in seconds.
    OrderSent {
        side: SideId,
        unit: UnitId,
        eta: u32,
        link: LinkId,
    },
    /// None of the unit's links could reach it: out of range, out of sight or
    /// jammed.
    OrderNotSent {
        side: SideId,
        unit: UnitId,
    },
    /// The enemy took the messenger on the road (`side` sent it).
    MessageCaptured {
        side: SideId,
        unit: UnitId,
    },
    OrderReceived {
        side: SideId,
        unit: UnitId,
    },
    /// The unit's report that the order arrived has reached the general.
    OrderAcknowledged {
        side: SideId,
        unit: UnitId,
    },
    /// The courier found the unit routing or gone.
    OrderLost {
        side: SideId,
        unit: UnitId,
    },
    /// A charge struck home.
    Charge {
        side: SideId,
        unit: UnitId,
        target: UnitId,
    },
    MoraleChanged {
        side: SideId,
        unit: UnitId,
        from: MoraleState,
        to: MoraleState,
    },
    UnitLost {
        side: SideId,
        unit: UnitId,
        reason: Gone,
    },
    BattleEnded {
        winner: Option<SideId>,
        reason: EndReason,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub enum EndReason {
    /// An army has no fighting units left.
    ArmyBroken,
    /// The time limit ran out.
    TimeUp,
}
