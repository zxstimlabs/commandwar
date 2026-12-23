use serde::{Deserialize, Serialize};
use warcomputer::MoraleState;

use crate::data::{LinkId, SignalId, WeatherId};
use crate::world::{Gone, LeaderId, SideId, UnitId};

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
    /// The weather turns. Everyone sees it.
    WeatherChanged {
        weather: WeatherId,
    },
    /// An order went out; `eta` is its travel time in seconds. `by` is the
    /// commander who sent it, or `None` for the general; the same holds below.
    OrderSent {
        side: SideId,
        unit: UnitId,
        eta: u32,
        link: LinkId,
        by: Option<LeaderId>,
    },
    /// None of the unit's links could reach it: out of range, out of sight or
    /// jammed.
    OrderNotSent {
        side: SideId,
        unit: UnitId,
        by: Option<LeaderId>,
    },
    /// The enemy took a messenger on the road (`side` sent it), going to or
    /// coming from this block or commander.
    MessageCaptured {
        side: SideId,
        unit: Option<UnitId>,
        leader: Option<LeaderId>,
    },
    OrderReceived {
        side: SideId,
        unit: UnitId,
    },
    /// The unit's report that the order arrived has reached whoever sent it.
    OrderAcknowledged {
        side: SideId,
        unit: UnitId,
        by: Option<LeaderId>,
    },
    /// The messenger found the unit routing or gone, or the sender no longer
    /// above it in the chain of command.
    OrderLost {
        side: SideId,
        unit: UnitId,
    },
    /// A directive went out to a commander.
    DirectiveSent {
        side: SideId,
        leader: LeaderId,
        eta: u32,
        link: LinkId,
        by: Option<LeaderId>,
    },
    DirectiveNotSent {
        side: SideId,
        leader: LeaderId,
        by: Option<LeaderId>,
    },
    DirectiveReceived {
        side: SideId,
        leader: LeaderId,
    },
    /// The commander's report that the directive arrived has reached whoever sent it.
    DirectiveAcknowledged {
        side: SideId,
        leader: LeaderId,
        by: Option<LeaderId>,
    },
    /// A waiting directive's trigger fired, and the commander took it up.
    DirectiveStarted {
        side: SideId,
        leader: LeaderId,
    },
    /// A signal was given.
    SignalGiven {
        side: SideId,
        signal: SignalId,
        by: Option<LeaderId>,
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
    /// A general learns that a block's drill fired, or with `fired` false, that
    /// it was cleared: from the block's report, or seeing it himself.
    DrillReported {
        side: SideId,
        unit: UnitId,
        fired: bool,
    },
    /// A pack's hooks failed and are off for the rest of the battle: a notice
    /// for the pack's author, the same on every machine.
    HookStopped {
        pack: String,
        why: String,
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
