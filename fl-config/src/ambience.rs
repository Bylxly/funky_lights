//! Ambiences: calm light that runs without music.

use crate::ConfigError;
use crate::look::invalid;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::Path;

const CYCLE_SECS: std::ops::RangeInclusive<f32> = 0.2..=3600.0;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ambience {
    pub name: String,
    pub effect: Effect,
    /// Flow: time for one round through the colors. Flicker: time from flare to flare.
    pub cycle_secs: f32,
    /// Flow: the part of a round that the lamps are spread over, from 0 to 1.
    #[serde(default)]
    pub spread: f32,
    /// Red, green, blue, white. Never empty in a loaded ambience.
    pub colors: Vec<[u8; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    /// Fades from color to color and back to the first.
    Flow,
    /// Flickers like a fire, between the first color when dark and the last when bright.
    Flicker,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AmbienceFile {
    ambiences: Vec<Ambience>,
}

/// Loads at least one ambience; their names are unique.
pub fn load_ambiences(path: &Path) -> Result<Vec<Ambience>, ConfigError> {
    parse(&std::fs::read_to_string(path)?)
}

fn parse(data: &str) -> Result<Vec<Ambience>, ConfigError> {
    let AmbienceFile { ambiences } = toml::from_str(data)?;
    if ambiences.is_empty() {
        return Err(invalid("ambiences", "needs at least one ambience"));
    }
    let mut names = HashSet::new();
    for ambience in &ambiences {
        ambience.validate()?;
        if !names.insert(&ambience.name) {
            return Err(ConfigError::DuplicateName { type_name: "Ambience", name: ambience.name.clone() });
        }
    }
    Ok(ambiences)
}

impl Ambience {
    fn validate(&self) -> Result<(), ConfigError> {
        let name = &self.name;
        if name.is_empty() {
            return Err(ConfigError::EmptyName { type_name: "Ambience" });
        }
        if !CYCLE_SECS.contains(&self.cycle_secs) {
            return Err(invalid(&format!("{name}: cycle_secs"), "needs to be between 0.2 and 3600"));
        }
        if !(0.0..=1.0).contains(&self.spread) {
            return Err(invalid(&format!("{name}: spread"), "needs to be between 0.0 and 1.0"));
        }
        if self.colors.is_empty() {
            return Err(invalid(&format!("{name}: colors"), "needs at least one color"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ambience(name: &str, effect: &str, rest: &str) -> String {
        format!("[[ambiences]]\nname = \"{name}\"\neffect = \"{effect}\"\n{rest}\n")
    }

    const REST: &str = "cycle_secs = 10.0\ncolors = [[1, 2, 3, 4]]";

    #[test]
    fn the_shipped_ambiences_are_valid() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../config/ambiences.toml");
        let names: Vec<_> = load_ambiences(&path).unwrap().into_iter().map(|ambience| ambience.name).collect();
        assert_eq!(names, ["Kaminfeuer", "Sonnenuntergang", "Ozean", "Regenbogen"]);
    }

    #[test]
    fn mistakes_are_named() {
        for (data, expected) in [
            ("ambiences = []".into(), "at least one ambience"),
            (ambience("", "flow", REST), "Ambience"),
            (ambience("A", "blink", REST), "blink"),
            (ambience("A", "flow", "cycle_secs = 0.0\ncolors = [[1, 2, 3, 4]]"), "cycle_secs"),
            (ambience("A", "flow", "cycle_secs = nan\ncolors = [[1, 2, 3, 4]]"), "cycle_secs"),
            (ambience("A", "flow", "cycle_secs = 9.0\ncolors = []"), "at least one color"),
            (ambience("A", "flow", &format!("spread = 2.0\n{REST}")), "spread"),
            (ambience("A", "flow", &format!("sped = 2.0\n{REST}")), "sped"),
            (ambience("A", "flow", REST) + &ambience("A", "flow", REST), "'A'"),
        ] {
            let error = parse(&data).unwrap_err().to_string();
            assert!(error.contains(expected), "{error:?} should name {expected:?}");
        }
    }
}
