//! How WarBrain handles a block, from its tags.

use warsim::UnitType;

/// The part a block plays in WarBrain's plans. Until doctrine comes from War Packs,
/// WarBrain reads two tags: `artillery` and `mounted`. Every other block fights
/// on foot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Holds the line and closes to fight; can't catch running men.
    Foot,
    /// Charges, rides down guns and broken troops, and stays clear of formed foot.
    Mounted,
    /// Placed on high ground before the battle and fires from afar.
    Guns,
}

pub fn role(t: &UnitType) -> Role {
    if t.has_tag("artillery") {
        Role::Guns
    } else if t.has_tag("mounted") {
        Role::Mounted
    } else {
        Role::Foot
    }
}
