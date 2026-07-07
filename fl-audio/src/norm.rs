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
    smoothing_mid: f32,
    smoothing_high: f32,

    // Decaying maximum of the gated sub-bass flux; used to normalize
    // kick brightness independent of the absolute music volume.
    flux_peak: f32,
    flux_peak_decay: f32,
}

/// Below this peak level the signal counts as silence and stays dark,
/// so noise is not normalized up to full brightness.
const FLUX_PEAK_FLOOR: f32 = 1.0;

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
            smoothing_mid: config.get_smoothing_mid(),
            smoothing_high: config.get_smoothing_high(),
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
        if mid > self.max_mid { self.max_mid = mid; }
        if high > self.max_high { self.max_high = high; }

        // Slowly decay the maximum
        self.max_bass *= 0.995;
        self.max_mid *= 0.999;
        self.max_high *= 0.999;

        // --- Sub-bass: adaptive peak normalization ---
        self.flux_peak = (self.flux_peak * self.flux_peak_decay).max(sub_bass);
        let normalized_sub_bass = if self.flux_peak > FLUX_PEAK_FLOOR {
            (sub_bass / self.flux_peak).min(1.0)
        } else {
            0.0
        };

        // --- bass/mid/high: relative normalization ---
        let normalized_bass = if self.max_bass > 0.0 { bass / self.max_bass } else { 0.0 };
        let normalized_mid  = if self.max_mid  > 0.0 { mid  / self.max_mid  } else { 0.0 };
        let normalized_high = if self.max_high > 0.0 { high / self.max_high } else { 0.0 };

        // --- Smoothing ---
        // Sub-bass: envelope follower (instant attack, gradual release)
        // gives a clean flash with fade-out per kick instead of flicker
        self.smoothed_sub_bass = if normalized_sub_bass > self.smoothed_sub_bass {
            normalized_sub_bass            // instant attack: jump straight up
        } else {
            self.smoothed_sub_bass * self.sub_bass_release
        };

        self.smoothed_bass = self.smoothed_bass * self.smoothing_bass
            + normalized_bass * (1.0 - self.smoothing_bass);
        self.smoothed_mid = self.smoothed_mid * self.smoothing_mid
            + normalized_mid * (1.0 - self.smoothing_mid);
        self.smoothed_high = self.smoothed_high * self.smoothing_high
            + normalized_high * (1.0 - self.smoothing_high);

        (
            self.smoothed_sub_bass,
            self.smoothed_bass,
            self.smoothed_mid,
            self.smoothed_high,
            normalized_sub_bass, // exposed for pipeline diagnostics
        )
    }
}
