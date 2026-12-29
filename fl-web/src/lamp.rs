//! What the portal knows about each lamp. Serializable, so it can be saved as a scene later.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Music,
    Static,
    Off,
}

/// Color and brightness are kept in every mode, so a lamp returns to them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    pub mode: Mode,
    /// Red, green, blue as the color picker shows them.
    pub color: [u8; 3],
    pub brightness: u8,
}

impl Default for Setting {
    fn default() -> Self {
        Self { mode: Mode::Music, color: [255; 3], brightness: 255 }
    }
}

impl Setting {
    /// The picked color for an RGBW lamp: the white LED takes over the share that
    /// red, green and blue have in common. It gives a cleaner white than mixing.
    pub fn rgbw(&self) -> (u8, u8, u8, u8) {
        let [r, g, b] = self.color;
        let white = r.min(g).min(b);
        (r - white, g - white, b - white, white)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lamp {
    pub label: String,
    #[serde(flatten)]
    pub setting: Setting,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgbw(color: [u8; 3]) -> (u8, u8, u8, u8) {
        Setting { color, ..Setting::default() }.rgbw()
    }

    #[test]
    fn the_white_led_takes_the_common_share() {
        assert_eq!(rgbw([255, 255, 255]), (0, 0, 0, 255));
        assert_eq!(rgbw([255, 0, 0]), (255, 0, 0, 0));
        assert_eq!(rgbw([255, 100, 40]), (215, 60, 0, 40));
    }
}
