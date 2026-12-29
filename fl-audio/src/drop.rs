use fl_config::AudioConfig;
use std::collections::VecDeque;

/// The breakdown may end this long before the drop: build-ups often have a
/// drum fill or a last kick right before it.
const FILL_SECS: f32 = 2.5;

/// Kick strength is the mean flux over this time.
const STRENGTH_SECS: f32 = 1.0;

/// The second kick of the drop comes this long after the first one
/// (75 to 300 bpm). Until the minimum, a kick may still build up.
const MIN_BEAT_SECS: f32 = 0.2;
const MAX_BEAT_SECS: f32 = 0.8;

/// The second kick needs this fraction of the first one's strength. The kicks
/// of a fill usually fade out instead.
const SECOND_KICK_LEVEL: f32 = 0.5;

/// Between the two kicks the bass has to reach this fraction of its long-term peak.
const MIN_BASS_LEVEL: f32 = 0.5;

/// The beat has to be this many times stronger than in the second before it,
/// otherwise it was already running.
const NEW_BEAT_RATIO: f32 = 2.0;

/// A kick only counts if it reaches this fraction of the long-term kick peak.
const MIN_KICK_LEVEL: f32 = 0.35;

/// During the breakdown the mids have to keep at least this fraction of their
/// long-term peak. Otherwise it was a pause between songs, not a breakdown.
const MIN_MUSIC_LEVEL: f32 = 0.15;

/// In the new beat the mean flux has to be this many times the mean level of
/// the mids. Quiet kicks in an intro stay far below.
const MIN_KICK_TO_MID: f32 = 3.0;

/// Half-lives of the long-term peaks. The kick and bass peaks have to outlast
/// a breakdown of a minute.
const BEAT_PEAK_HALF_LIFE_SECS: f32 = 60.0;
const MID_PEAK_HALF_LIFE_SECS: f32 = 20.0;

#[derive(Clone, Copy)]
struct Frame {
    flux: f32,
    /// Mean flux of the last `STRENGTH_SECS`, including this frame.
    kick_strength: f32,
    mid: f32,
}

/// First kick of a possible drop, waiting for the second one.
struct Candidate {
    frames: u32,
    peak_flux: f32,
    flux_sum: f32,
    bass_sum: f32,
    bass_peak: f32,
    mid_sum: f32,
    /// Mean flux the beat needs; None if there was no breakdown before it.
    needed_strength: Option<f32>,
}

/// Recognizes the drop: the beat comes back at full strength after a long
/// breakdown.
///
/// It fires on the second kick of the new beat, because the first one alone
/// cannot be told from a drum fill at the end of the build-up.
///
/// The beat also has to suit a strobe: in techno, schranz or trance the bass
/// rolls on between the kicks, while in pop and hip-hop it drops to a fraction
/// of the kick. That is the bass fullness, mean bass / peak bass of one beat.
///
/// All levels are relative to the music itself, so the volume does not matter.
pub(crate) struct DropDetector {
    frames_per_sec: f32,
    /// The last `drop_breakdown_secs`, oldest first.
    history: VecDeque<Frame>,
    history_frames: usize,
    kick_ratio: f32,
    min_bass_fullness: f32,

    kick_peak: f32,
    bass_level: f32,
    bass_peak: f32,
    mid_level: f32,
    mid_peak: f32,

    candidate: Option<Candidate>,
    /// Frames until the next drop may fire.
    pause_left: u32,
}

impl DropDetector {
    pub(crate) fn new(config: &AudioConfig) -> Self {
        let frames_per_sec = config.get_sample_rate() as f32 / config.get_buffer_size() as f32;
        let history_frames = (config.get_drop_breakdown_secs() * frames_per_sec) as usize;
        Self {
            frames_per_sec,
            // reserved up front: `process` runs inside the realtime audio callback
            history: VecDeque::with_capacity(history_frames + 1),
            history_frames,
            kick_ratio: config.get_drop_kick_ratio(),
            min_bass_fullness: config.get_drop_bass_fullness(),
            kick_peak: 0.0,
            bass_level: 0.0,
            bass_peak: 0.0,
            mid_level: 0.0,
            mid_peak: 0.0,
            candidate: None,
            pause_left: 0,
        }
    }

    /// Takes the raw (not normalized) levels of one frame and returns true on
    /// the frame where a drop is recognized. `is_kick`: the kick gate is open.
    pub(crate) fn process(&mut self, flux: f32, is_kick: bool, bass: f32, mid: f32) -> bool {
        let is_loud_kick = is_kick && flux >= MIN_KICK_LEVEL * self.kick_peak;
        self.track_levels(flux, bass, mid);

        let is_drop = self.is_second_kick_of_drop(flux, is_loud_kick, bass, mid) && self.pause_left == 0;
        self.pause_left = self.pause_left.saturating_sub(1);
        if is_drop {
            self.pause_left = self.frames(STRENGTH_SECS) as u32;
        }
        if is_loud_kick && self.candidate.is_none() {
            self.candidate = Some(Candidate {
                frames: 0,
                peak_flux: flux,
                flux_sum: flux,
                bass_sum: bass,
                bass_peak: bass,
                mid_sum: mid,
                needed_strength: self.strength_needed_after_breakdown(),
            });
        }

        self.remember(flux, mid);
        is_drop
    }

    fn frames(&self, secs: f32) -> usize {
        (secs * self.frames_per_sec) as usize
    }

    fn track_levels(&mut self, flux: f32, bass: f32, mid: f32) {
        let decay = |half_life: f32| 0.5f32.powf(1.0 / (half_life * self.frames_per_sec));
        let (beat_decay, mid_decay) = (decay(BEAT_PEAK_HALF_LIFE_SECS), decay(MID_PEAK_HALF_LIFE_SECS));
        // running averages over about one second
        let smoothing = 1.0 / self.frames_per_sec.max(1.0);
        self.bass_level += smoothing * (bass - self.bass_level);
        self.mid_level += smoothing * (mid - self.mid_level);
        self.kick_peak = (self.kick_peak * beat_decay).max(flux);
        self.bass_peak = (self.bass_peak * beat_decay).max(self.bass_level);
        self.mid_peak = (self.mid_peak * mid_decay).max(self.mid_level);
    }

    /// Follows the current candidate until its second kick decides about it.
    fn is_second_kick_of_drop(&mut self, flux: f32, is_loud_kick: bool, bass: f32, mid: f32) -> bool {
        let elapsed_secs = |frames: u32| frames as f32 / self.frames_per_sec;
        let Some(first) = &mut self.candidate else { return false };
        // strength of the beat from the first kick up to just before this frame
        let strength = first.flux_sum / (first.frames + 1) as f32;
        first.frames += 1;
        first.flux_sum += flux;
        first.bass_sum += bass;
        first.bass_peak = first.bass_peak.max(bass);
        first.mid_sum += mid;

        if elapsed_secs(first.frames) < MIN_BEAT_SECS {
            first.peak_flux = first.peak_flux.max(flux);
            return false;
        }
        if elapsed_secs(first.frames) > MAX_BEAT_SECS {
            self.candidate = None;
            return false;
        }
        if !is_loud_kick || flux < SECOND_KICK_LEVEL * first.peak_flux {
            return false;
        }
        let frames = (first.frames + 1) as f32;
        let bass_mean = first.bass_sum / frames;
        let bass_is_back = bass_mean >= MIN_BASS_LEVEL * self.bass_peak;
        let suits_strobe = bass_mean >= self.min_bass_fullness * first.bass_peak
            && strength >= MIN_KICK_TO_MID * first.mid_sum / frames;
        let is_drop = bass_is_back && suits_strobe && first.needed_strength.is_some_and(|needed| strength >= needed);
        self.candidate = None;
        is_drop
    }

    /// If the music before the current frame was a breakdown, returns the
    /// kick strength a beat needs to count as a drop.
    fn strength_needed_after_breakdown(&self) -> Option<f32> {
        if self.history.len() < self.history_frames {
            return None;
        }
        let breakdown_frames = self.history_frames.saturating_sub(self.frames(FILL_SECS)).max(1);
        let breakdown = || self.history.iter().take(breakdown_frames);
        let mid_mean = breakdown().map(|frame| frame.mid).sum::<f32>() / breakdown_frames as f32;
        if mid_mean <= MIN_MUSIC_LEVEL * self.mid_peak {
            return None;
        }
        // the first second still averages in what was before the breakdown
        let strongest = breakdown()
            .skip(self.frames(STRENGTH_SECS))
            .map(|frame| frame.kick_strength)
            .fold(0.0f32, f32::max);
        let just_before = self.history.back().map_or(0.0, |frame| frame.kick_strength);
        Some((self.kick_ratio * strongest).max(NEW_BEAT_RATIO * just_before))
    }

    fn remember(&mut self, flux: f32, mid: f32) {
        let frames = self.frames(STRENGTH_SECS).max(1);
        let recent: f32 = self.history.iter().rev().take(frames - 1).map(|frame| frame.flux).sum();
        self.history.push_back(Frame { flux, kick_strength: (recent + flux) / frames as f32, mid });
        if self.history.len() > self.history_frames {
            self.history.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fl_config::loader::load_audio_config;
    use std::path::Path;

    /// Levels of live recordings (see `--debug-csv`), without audio.
    /// Long intro, the beat starts at 19.1 s.
    const INTRO: &str = include_str!("../tests/data/live_intro_drop.csv");
    /// A whole track. The drop comes at 129.6 s after a breakdown of 50 s, with
    /// a fill at 128.0 s. The beat also returns at 52.8 s after a 13 s break
    /// and at 193.6 s after a short one; both are no drops.
    const TRACK: &str = include_str!("../tests/data/live_trance_track.csv");
    /// First 40 s of a schranz track: a single hit at 21.7 s, the drop at 22.7 s.
    const SCHRANZ: &str = include_str!("../tests/data/live_schranz_start.csv");
    /// First 60 s of a hip-hop song that should get no strobe. Quiet kicks from
    /// 19 s on, the full beat from 35.3 s on.
    const HIP_HOP: &str = include_str!("../tests/data/live_hiphop_start.csv");
    const FRAMES_PER_SEC: f32 = 44100.0 / 1024.0;

    /// Drop times in s when the recording is played from `start` on.
    fn drops(recording: &str, start: f32, volume: f32) -> Vec<f32> {
        let config = load_audio_config(Path::new("../config/audio.toml")).unwrap();
        let mut detector = DropDetector::new(&config);
        // the program runs before the music starts
        for _ in 0..1000 {
            detector.process(0.0, false, 0.0, 0.0);
        }
        let mut drops = Vec::new();
        let first = (start * FRAMES_PER_SEC) as usize;
        for (number, row) in recording.lines().skip(1).enumerate().skip(first) {
            let values: Vec<f32> = row.split(',').map(|value| value.parse().unwrap()).collect();
            let [flux, is_kick, bass, mid] = values[..] else { panic!("bad row {number}: {row}") };
            if detector.process(flux * volume, is_kick > 0.0, bass * volume, mid * volume) {
                drops.push(number as f32 / FRAMES_PER_SEC);
            }
        }
        drops
    }

    fn assert_one_drop(drops: &[f32], first_kick: f32, context: &str) {
        assert_eq!(drops.len(), 1, "{context}: {drops:?}");
        // on the second kick, so up to one beat later
        assert!((first_kick..first_kick + 0.6).contains(&drops[0]), "{context}: {drops:?}");
    }

    #[test]
    fn finds_only_the_real_drop_at_any_volume() {
        for volume in [0.1, 1.0, 10.0] {
            assert_one_drop(&drops(INTRO, 0.0, volume), 19.0, "intro");
            assert_one_drop(&drops(TRACK, 0.0, volume), 129.5, "track");
            assert_one_drop(&drops(SCHRANZ, 0.0, volume), 22.6, "schranz");
        }
    }

    #[test]
    fn hip_hop_gets_no_drop() {
        for volume in [0.1, 1.0, 10.0] {
            assert_eq!(drops(HIP_HOP, 0.0, volume), [], "volume {volume}");
        }
    }

    #[test]
    fn finds_the_drop_when_the_track_is_started_in_the_breakdown() {
        for start in [60.0, 110.0, 115.0, 120.0] {
            assert_one_drop(&drops(TRACK, start, 1.0), 129.5, &format!("from {start} s"));
        }
    }
}
