//! What a saved scene contains.

use crate::lamp::Setting;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Looks, ambiences and lamps are kept by name, so a scene survives reordered config files.
/// Lamps that are not in it play music, and an unknown look or ambience means the first one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub look: String,
    /// Missing in scenes from before there were ambiences.
    #[serde(default)]
    pub ambience: String,
    pub lamps: BTreeMap<String, Setting>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SavedScene {
    pub id: i64,
    pub name: String,
    pub scene: Scene,
}

/// What the lamps do at the moment, kept for the next start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub scene: Scene,
    /// The saved scene the lamps were last set to.
    pub active: Option<i64>,
}
