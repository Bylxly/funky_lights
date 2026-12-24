/// Length of one flash (90 ms). A DMX frame takes about 50 ms, so a shorter
/// flash could fall between two frames.
const FLASH_FRAMES: u32 = 6;

/// Minimum distance between two flashes (210 ms), so a kick that is detected
/// twice, or a quick double kick, gives one flash.
const MIN_FLASH_DISTANCE: u32 = 14;

/// Without a kick for this long (about 1 s) the strobe ends early, so the
/// lamps do not stay dark when the beat stops.
const MAX_KICK_PAUSE: u32 = 67;

/// The sub-bass brightness jumps from dark to above this level on every kick.
const KICK_LEVEL: f32 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum StrobeState {
    /// No strobe, the lamps show the normal scene.
    Off,
    Flash,
    /// Dark gap between two flashes.
    Dark,
}

/// Flashes on the beat after a drop: once on the drop itself and then on every
/// kick, until the configured duration is over.
pub(crate) struct DropStrobe {
    duration_frames: u32,
    frames_remaining: u32,
    frames_since_flash: u32,
    seen_drops: u32,
    previous_sub_bass: f32,
}

impl DropStrobe {
    pub(crate) fn new(duration_frames: u32) -> Self {
        Self {
            duration_frames,
            frames_remaining: 0,
            frames_since_flash: 0,
            seen_drops: 0,
            previous_sub_bass: 0.0,
        }
    }

    /// Call once per render frame with the current drop counter and sub-bass brightness.
    pub(crate) fn update(&mut self, drop_count: u32, sub_bass: f32) -> StrobeState {
        let is_kick = sub_bass >= KICK_LEVEL && self.previous_sub_bass < KICK_LEVEL;
        self.previous_sub_bass = sub_bass;

        if drop_count != self.seen_drops {
            self.seen_drops = drop_count;
            self.frames_remaining = self.duration_frames;
            self.frames_since_flash = 0;
        } else {
            self.frames_remaining = self.frames_remaining.saturating_sub(1);
            self.frames_since_flash = self.frames_since_flash.saturating_add(1);
            if is_kick && self.frames_since_flash >= MIN_FLASH_DISTANCE {
                self.frames_since_flash = 0;
            }
        }

        if self.frames_since_flash > MAX_KICK_PAUSE {
            self.frames_remaining = 0;
        }
        if self.frames_remaining == 0 {
            StrobeState::Off
        } else if self.frames_since_flash < FLASH_FRAMES {
            StrobeState::Flash
        } else {
            StrobeState::Dark
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use StrobeState::*;

    /// Frames on which a flash starts. The drop is on frame 0, `kicks` are the
    /// frames of the following kicks, each fading out like the real sub-bass.
    fn run(duration: u32, frames: u32, kicks: &[u32]) -> (Vec<u32>, Vec<StrobeState>) {
        let mut strobe = DropStrobe::new(duration);
        assert_eq!(strobe.update(0, 0.0), Off);
        let mut sub_bass = 1.0;
        let states: Vec<_> = (0..frames)
            .map(|frame| {
                sub_bass = if kicks.contains(&frame) { 1.0 } else { sub_bass * 0.6 };
                strobe.update(1, sub_bass)
            })
            .collect();
        let starts = (0..frames)
            .filter(|&f| states[f as usize] == Flash && (f == 0 || states[f as usize - 1] != Flash))
            .collect();
        (starts, states)
    }

    #[test]
    fn flashes_on_the_drop_and_on_every_kick_until_the_time_is_over() {
        // a kick every 26 frames = 0.39 s = 154 bpm
        let (starts, states) = run(100, 160, &[26, 52, 78, 104, 130]);
        assert_eq!(starts, [0, 26, 52, 78]);
        assert_eq!(states[5..7], [Flash, Dark]);
        assert_eq!(states[99..101], [Dark, Off]);
    }

    #[test]
    fn double_kick_gives_one_flash() {
        let (starts, _) = run(100, 60, &[5, 12, 26]);
        assert_eq!(starts, [0, 26]);
    }

    #[test]
    fn ends_early_when_the_beat_stops() {
        let (_, states) = run(1000, 200, &[26]);
        assert_eq!(states[26 + 67], Dark);
        assert!(states[26 + 68..].iter().all(|state| *state == Off));
    }

    #[test]
    fn kicks_without_a_drop_do_not_flash() {
        let mut strobe = DropStrobe::new(100);
        assert!([0.0, 1.0, 0.2, 1.0].iter().all(|&sub_bass| strobe.update(0, sub_bass) == Off));
    }
}
