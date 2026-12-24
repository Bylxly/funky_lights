use fl_config::AudioConfig;
use std::collections::VecDeque;

/// The breakdown window ends this long before the current frame, so a drum
/// fill or bass pick-up right before the drop does not count against it.
const PICKUP_SECS: f32 = 0.5;

/// Half-life of the long-term kick and mid peaks that define "loud for this song".
const PEAK_HALF_LIFE_SECS: f32 = 20.0;

/// A drop kick has to reach this fraction of the long-term kick peak.
const MIN_KICK_LEVEL: f32 = 0.35;

/// During the breakdown the mids have to keep at least this fraction of their
/// long-term peak. Otherwise it was a pause between songs, not a breakdown.
const MIN_MUSIC_LEVEL: f32 = 0.15;

/// The kick shows up in the flux before the bass band has fully risen.
/// This many frames after the kick the bass may still confirm the drop.
const BASS_CONFIRM_FRAMES: u32 = 5;

#[derive(Clone, Copy)]
struct Frame {
    flux: f32,
    bass: f32,
    mid: f32,
}

/// Recognizes the drop: the moment kick and bass come back after a breakdown.
///
/// Every loud kick is compared with the breakdown window before it. It is a
/// drop if kick and bass are several times stronger than anything there, while
/// the mids kept playing. All levels are relative, so the volume does not matter.
pub(crate) struct DropDetector {
    /// Breakdown window (oldest first) followed by the pick-up frames.
    history: VecDeque<Frame>,
    breakdown_frames: usize,
    history_frames: usize,
    kick_ratio: f32,
    bass_ratio: f32,
    cooldown_frames: u32,

    cooldown_left: u32,
    kick_peak: f32,
    mid_level: f32,
    mid_peak: f32,
    peak_decay: f32,
    mid_smoothing: f32,
    /// Set by a drop kick that still waits for the bass: (bass level needed, frames left).
    pending: Option<(f32, u32)>,
}

impl DropDetector {
    pub(crate) fn new(config: &AudioConfig) -> Self {
        let frames_per_sec = config.get_sample_rate() as f32 / config.get_buffer_size() as f32;
        let breakdown_frames = ((config.get_drop_breakdown_secs() * frames_per_sec) as usize).max(1);
        let history_frames = breakdown_frames + (PICKUP_SECS * frames_per_sec) as usize;
        Self {
            // reserved up front: `process` runs inside the realtime audio callback
            history: VecDeque::with_capacity(history_frames + 1),
            breakdown_frames,
            history_frames,
            kick_ratio: config.get_drop_kick_ratio(),
            bass_ratio: config.get_drop_bass_ratio(),
            cooldown_frames: (config.get_drop_cooldown_secs() * frames_per_sec) as u32,
            cooldown_left: 0,
            kick_peak: 0.0,
            mid_level: 0.0,
            mid_peak: 0.0,
            peak_decay: 0.5f32.powf(1.0 / (PEAK_HALF_LIFE_SECS * frames_per_sec)),
            mid_smoothing: 1.0 / frames_per_sec.max(1.0),
            pending: None,
        }
    }

    /// Takes the raw (not normalized) levels of one frame and returns true on
    /// the frame where a drop hits. `is_kick`: the kick gate is open.
    pub(crate) fn process(&mut self, flux: f32, is_kick: bool, bass: f32, mid: f32) -> bool {
        self.mid_level += self.mid_smoothing * (mid - self.mid_level);
        self.mid_peak = (self.mid_peak * self.peak_decay).max(self.mid_level);
        let is_loud_kick = is_kick && flux >= MIN_KICK_LEVEL * self.kick_peak;
        self.kick_peak = (self.kick_peak * self.peak_decay).max(flux);

        let is_drop = if self.cooldown_left > 0 {
            self.cooldown_left -= 1;
            false
        } else {
            if is_loud_kick {
                if let Some(bass_needed) = self.bass_needed_after_breakdown(flux) {
                    self.pending = Some((bass_needed, BASS_CONFIRM_FRAMES));
                }
            }
            self.confirm_with_bass(bass)
        };
        if is_drop {
            self.cooldown_left = self.cooldown_frames;
        }

        self.history.push_back(Frame { flux, bass, mid });
        if self.history.len() > self.history_frames {
            self.history.pop_front();
        }
        is_drop
    }

    /// If the window before this kick was a breakdown, returns the bass level
    /// that would make the kick a drop.
    fn bass_needed_after_breakdown(&self, flux: f32) -> Option<f32> {
        if self.history.len() < self.history_frames {
            return None;
        }
        let breakdown = self.history.iter().take(self.breakdown_frames);
        let (mut max_flux, mut bass_sum, mut mid_sum) = (0.0f32, 0.0, 0.0);
        for frame in breakdown {
            max_flux = max_flux.max(frame.flux);
            bass_sum += frame.bass;
            mid_sum += frame.mid;
        }
        let frames = self.breakdown_frames as f32;
        let kick_is_back = flux >= self.kick_ratio * max_flux;
        let music_was_playing = mid_sum / frames > MIN_MUSIC_LEVEL * self.mid_peak;
        (kick_is_back && music_was_playing).then_some(self.bass_ratio * bass_sum / frames)
    }

    fn confirm_with_bass(&mut self, bass: f32) -> bool {
        let Some((bass_needed, frames_left)) = self.pending else { return false };
        let confirmed = bass >= bass_needed;
        self.pending = (!confirmed && frames_left > 0).then(|| (bass_needed, frames_left - 1));
        confirmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fl_config::loader::load_audio_config;
    use std::path::Path;

    /// Levels of a real live recording with two drops, at 19.1 s and 46.4 s.
    /// The music stops at 55 s, followed by silence.
    const RECORDING: &str = include_str!("../tests/data/live_two_drops.csv");
    const FRAMES_PER_SEC: f32 = 44100.0 / 1024.0;

    fn drops_in_recording(volume: f32) -> Vec<f32> {
        let config = load_audio_config(Path::new("../config/audio.toml")).unwrap();
        let mut detector = DropDetector::new(&config);
        let mut drops = Vec::new();
        for (number, row) in RECORDING.lines().skip(1).enumerate() {
            let values: Vec<f32> = row.split(',').map(|value| value.parse().unwrap()).collect();
            let [flux, is_kick, bass, mid] = values[..] else { panic!("bad row {number}: {row}") };
            if detector.process(flux * volume, is_kick > 0.0, bass * volume, mid * volume) {
                drops.push(number as f32 / FRAMES_PER_SEC);
            }
        }
        drops
    }

    #[test]
    fn finds_exactly_the_two_drops_of_a_live_recording_at_any_volume() {
        for volume in [0.1, 1.0, 10.0] {
            let drops = drops_in_recording(volume);
            assert_eq!(drops.len(), 2, "volume {volume}: {drops:?}");
            assert!((drops[0] - 19.1).abs() < 0.1 && (drops[1] - 46.4).abs() < 0.1, "{drops:?}");
        }
    }
}
