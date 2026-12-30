//! Strongly typed entity identifiers.

use serde::{Deserialize, Serialize};

/// Stable identifier of a rigid body within a [`crate::world::World`].
#[derive(
    Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct BodyId(pub u64);

/// Identifier of a mechanical constraint / element.
#[derive(
    Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct ConstraintId(pub u64);

/// Identifier of an optical object or emitter.
#[derive(
    Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug, Default, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct OpticId(pub u64);

impl BodyId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}
