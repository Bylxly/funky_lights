use fl_config::AudioConfig;

pub(crate) struct Normalizer {
    // Maximum tracking only for bass/mid/high
    max_bass: f32,
    max_mid: f32,
    max_high: f32,

    smoothed_sub_bass: f32,
    smoothed_bass: f32,
    smoothed_mid: f32,
    smoothed_high: f32,

    // Envelope release for sub-bass kick flashes (higher = longer fade-out)
    sub_bass_release: f32,
    smoothing_bass: f32,
    // Envelope release for mid/high flashes
    mid_release: f32,
    high_release: f32,

    // Decaying maximum of the gated sub-bass flux; used to normalize
    // kick brightness independent of the absolute music volume.
    flux_peak: f32,
    flux_peak_decay: f32,
}

/// Below this peak level the signal counts as silence and stays dark,
/// so noise is not normalized up to full brightness.
const FLUX_PEAK_FLOOR: f32 = 1.0;

/// Mean FFT magnitudes up to these levels count as silence and stay dark.
/// They sit just above input noise at -70 dBFS; music is far louder
/// (at normal volume its medians are about 11 / 2 / 0.5).
const BASS_SILENCE: f32 = 0.03;
const MID_SILENCE: f32 = 0.015;
const HIGH_SILENCE: f32 = 0.01;

/// Per-frame decay of the mid/high maximum (~5 s half-life), so both bands
/// recover quickly when the music gets quieter.
const MID_HIGH_MAX_DECAY: f32 = 0.997;

impl Normalizer {
    pub(crate) fn new(config: &AudioConfig) -> Self {
        Self {
            max_bass: 0.0,
            max_mid: 0.0,
            max_high: 0.0,
            smoothed_sub_bass: 0.0,
            smoothed_bass: 0.0,
            smoothed_mid: 0.0,
            smoothed_high: 0.0,
            sub_bass_release: config.get_smoothing_sub_bass(),
            smoothing_bass: config.get_smoothing_bass(),
            mid_release: config.get_smoothing_mid(),
            high_release: config.get_smoothing_high(),
            flux_peak: 0.0,
            flux_peak_decay: config.get_flux_peak_decay(),
        }
    }

    pub(crate) fn process(
        &mut self,
        sub_bass: f32,
        bass: f32,
        mid: f32,
        high: f32,
    ) -> (f32, f32, f32, f32, f32) {
        // --- Maximum tracking for bass/mid/high ---
        if bass > self.max_bass { self.max_bass = bass; }
        self.max_bass *= 0.995;
        self.max_mid = (self.max_mid * MID_HIGH_MAX_DECAY).max(mid);
        self.max_high = (self.max_high * MID_HIGH_MAX_DECAY).max(high);

        // --- Sub-bass: adaptive peak normalization ---
        self.flux_peak = (self.flux_peak * self.flux_peak_decay).max(sub_bass);
        let normalized_sub_bass = if self.flux_peak > FLUX_PEAK_FLOOR {
            (sub_bass / self.flux_peak).min(1.0)
        } else {
            0.0
        };

        // --- bass/mid/high: relative normalization ---
        let normalized_bass = if bass > BASS_SILENCE { bass / self.max_bass } else { 0.0 };
        let normalized_mid  = if mid  > MID_SILENCE  { mid  / self.max_mid  } else { 0.0 };
        let normalized_high = if high > HIGH_SILENCE { high / self.max_high } else { 0.0 };

        // --- Smoothing ---
        // Sub-bass: envelope follower (instant attack, gradual release)
        // gives a clean flash with fade-out per kick instead of flicker
        self.smoothed_sub_bass = follow_envelope(self.smoothed_sub_bass, normalized_sub_bass, self.sub_bass_release);

        self.smoothed_bass = self.smoothed_bass * self.smoothing_bass
            + normalized_bass * (1.0 - self.smoothing_bass);
        // Mid/high: same envelope follower, so claps and hi-hats flash
        // instead of being averaged away
        self.smoothed_mid = follow_envelope(self.smoothed_mid, normalized_mid, self.mid_release);
        self.smoothed_high = follow_envelope(self.smoothed_high, normalized_high, self.high_release);

        (
            self.smoothed_sub_bass,
            self.smoothed_bass,
            self.smoothed_mid,
            self.smoothed_high,
            normalized_sub_bass, // exposed for pipeline diagnostics
        )
    }
}

/// Instant attack, gradual release: jumps straight up to a louder `value`,
/// otherwise fades out by `release` per frame.
fn follow_envelope(current: f32, value: f32, release: f32) -> f32 {
    if value > current { value } else { current * release }
}
