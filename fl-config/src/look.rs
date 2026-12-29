//! Music looks: which color follows which part of the music.

use crate::ConfigError;
use serde::Deserialize;
use std::collections::HashSet;
use std::path::Path;

const MAX_ROTATION_SECS: f32 = 3600.0;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MusicLook {
    pub name: String,
    /// Time until the roles move on by one lamp; 0 keeps them in place.
    pub rotation_secs: f32,
    pub drop_strobe: bool,
    /// Never empty in a loaded look.
    pub roles: Vec<Role>,
}

/// What one lamp does: its color, and how much its brightness follows each band.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    /// Red, green, blue, white.
    pub color: [u8; 4],
    #[serde(default)]
    pub sub_bass: f32,
    #[serde(default)]
    pub bass: f32,
    #[serde(default)]
    pub mid: f32,
    #[serde(default)]
    pub high: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LookFile {
    looks: Vec<MusicLook>,
}

/// Loads at least one look; their names are unique.
pub fn load_music_looks(path: &Path) -> Result<Vec<MusicLook>, ConfigError> {
    parse(&std::fs::read_to_string(path)?)
}

fn parse(data: &str) -> Result<Vec<MusicLook>, ConfigError> {
    let LookFile { looks } = toml::from_str(data)?;
    if looks.is_empty() {
        return Err(invalid("looks", "needs at least one look"));
    }
    let mut names = HashSet::new();
    for look in &looks {
        look.validate()?;
        if !names.insert(&look.name) {
            return Err(ConfigError::DuplicateName { type_name: "MusicLook", name: look.name.clone() });
        }
    }
    Ok(looks)
}

impl MusicLook {
    fn validate(&self) -> Result<(), ConfigError> {
        let name = &self.name;
        if name.is_empty() {
            return Err(ConfigError::EmptyName { type_name: "MusicLook" });
        }
        if !(0.0..=MAX_ROTATION_SECS).contains(&self.rotation_secs) {
            return Err(invalid(&format!("{name}: rotation_secs"), "needs to be between 0 and 3600"));
        }
        if self.roles.is_empty() {
            return Err(invalid(&format!("{name}: roles"), "needs at least one role"));
        }
        for (role, number) in self.roles.iter().zip(1..) {
            let weights = [role.sub_bass, role.bass, role.mid, role.high];
            if !weights.iter().all(|weight| (0.0..=1.0).contains(weight)) {
                return Err(invalid(&format!("{name}: role {number}"), "bands need to be between 0.0 and 1.0"));
            }
            if weights.iter().all(|&weight| weight == 0.0) {
                return Err(invalid(&format!("{name}: role {number}"), "needs a band to follow"));
            }
        }
        Ok(())
    }
}

pub(crate) fn invalid(field: &str, reason: &str) -> ConfigError {
    ConfigError::InvalidValue { field: field.into(), reason: reason.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(name: &str, rotation_secs: &str, roles: &str) -> String {
        format!("[[looks]]\nname = \"{name}\"\nrotation_secs = {rotation_secs}\ndrop_strobe = true\nroles = [{roles}]\n")
    }

    const ROLE: &str = "{ color = [1, 2, 3, 4], bass = 0.5 }";

    #[test]
    fn the_shipped_looks_are_valid() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../config/looks.toml");
        assert_eq!(load_music_looks(&path).unwrap()[0].name, "Rot-Blau");
    }

    #[test]
    fn bands_that_are_left_out_have_no_weight() {
        let looks = parse(&look("A", "0.0", ROLE)).unwrap();
        assert_eq!(looks[0].roles, [Role { color: [1, 2, 3, 4], sub_bass: 0.0, bass: 0.5, mid: 0.0, high: 0.0 }]);
    }

    #[test]
    fn mistakes_are_named() {
        for (data, expected) in [
            ("looks = []".into(), "at least one look"),
            (look("", "1.0", ROLE), "MusicLook"),
            (look("A", "-1.0", ROLE), "rotation_secs"),
            (look("A", "nan", ROLE), "rotation_secs"),
            (look("A", "1.0", ""), "at least one role"),
            (look("A", "1.0", "{ color = [1, 2, 3, 4] }"), "role 1"),
            (look("A", "1.0", "{ color = [1, 2, 3, 4], bass = 7.0 }"), "role 1"),
            (look("A", "1.0", "{ color = [1, 2, 3, 4], kick = 1.0 }"), "kick"),
            (look("A", "1.0", ROLE) + &look("A", "1.0", ROLE), "'A'"),
        ] {
            let error = parse(&data).unwrap_err().to_string();
            assert!(error.contains(expected), "{error:?} should name {expected:?}");
        }
    }
}
