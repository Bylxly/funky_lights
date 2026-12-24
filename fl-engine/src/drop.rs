/// Turns the drop counter of the audio analysis into a strobe of fixed length.
pub(crate) struct DropStrobe {
    duration_frames: u32,
    frames_remaining: u32,
    seen_drops: u32,
}

impl DropStrobe {
    pub(crate) fn new(duration_frames: u32) -> Self {
        Self { duration_frames, frames_remaining: 0, seen_drops: 0 }
    }

    /// Call once per render frame; returns whether the strobe is on in this frame.
    pub(crate) fn update(&mut self, drop_count: u32) -> bool {
        if drop_count != self.seen_drops {
            self.seen_drops = drop_count;
            self.frames_remaining = self.duration_frames;
        }
        let is_on = self.frames_remaining > 0;
        self.frames_remaining = self.frames_remaining.saturating_sub(1);
        is_on
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_drop_gives_one_strobe_of_the_configured_length() {
        let mut strobe = DropStrobe::new(3);
        assert!(!strobe.update(0));
        // the counter keeps its value, because the engine polls faster than the audio frames
        let frames: Vec<bool> = (0..5).map(|_| strobe.update(1)).collect();
        assert_eq!(frames, [true, true, true, false, false]);
        assert!(strobe.update(2));
    }
}
