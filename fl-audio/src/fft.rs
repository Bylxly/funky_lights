use fl_config::{AudioConfig, BandConfig};
use num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

pub(crate) struct SpectralAnalyzer {
    fft: Arc<dyn Fft<f32>>,
    fft_len: usize,
    // Rolling time-domain window over the last `fft_window_frames` buffers.
    // A longer window narrows the FFT bins so the sub-bass band actually
    // separates kicks (~50 Hz) from basslines (~90 Hz+).
    window: Vec<f32>,
    hann: Vec<f32>,
    previous_magnitudes: Vec<f32>,
    flux_history: VecDeque<f32>,
    // Decaying maximum of the raw flux; gives the threshold a floor relative
    // to the recent kick level so noise flicker cannot open the gate.
    flux_max: f32,
    gate_open_left: u32,
    refractory_left: u32,

    // Bin ranges of the four bands, computed once instead of per frame.
    sub_bass_bins: Range<usize>,
    bass_bins: Range<usize>,
    mid_bins: Range<usize>,
    high_bins: Range<usize>,

    // Reused per-frame buffers: `analyze` runs inside the realtime audio
    // callback, where heap allocations can cause dropouts on a Pi.
    spectrum: Vec<Complex<f32>>,
    fft_scratch: Vec<Complex<f32>>,
    magnitudes: Vec<f32>,
    median_scratch: Vec<f32>,
}

/// A kick produces flux in two phases: the broadband onset transient first,
/// the sub fundamental of the pitch sweep 1-3 frames later. After a trigger
/// the gate stays open this many frames so both phases merge into one flash.
const KICK_OPEN_FRAMES: u32 = 4;

pub(crate) struct AnalysisResult {
    pub(crate) sub_bass: f32,
    pub(crate) bass: f32,
    pub(crate) mid: f32,
    pub(crate) high: f32,
    pub(crate) raw_flux: f32,
    pub(crate) threshold: f32,
}

impl SpectralAnalyzer {
    pub fn new(config: &AudioConfig) -> Self {
        let fft_len = (config.get_buffer_size() * config.get_fft_window_frames()) as usize;
        let fft = FftPlanner::new().plan_fft_forward(fft_len);
        let hann = (0..fft_len)
            .map(|i| 0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / (fft_len - 1) as f32).cos()))
            .collect();
        let bins = |band: &BandConfig| {
            band_bins(band.get_min(), band.get_max(), config.get_sample_rate(), fft_len)
        };
        let fft_scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
        Self {
            fft,
            fft_len,
            window: vec![0.0; fft_len],
            hann,
            previous_magnitudes: vec![0.0; fft_len / 2],
            flux_history: VecDeque::with_capacity(config.get_flux_window_frames() as usize + 1),
            flux_max: 0.0,
            gate_open_left: 0,
            refractory_left: 0,
            sub_bass_bins: bins(config.get_sub_bass()),
            bass_bins: bins(config.get_bass()),
            mid_bins: bins(config.get_mid()),
            high_bins: bins(config.get_high()),
            spectrum: vec![Complex::default(); fft_len],
            fft_scratch,
            magnitudes: vec![0.0; fft_len / 2],
            median_scratch: Vec::with_capacity(config.get_flux_window_frames() as usize + 1),
        }
    }

    pub(crate) fn analyze(&mut self, samples: &[f32], config: &AudioConfig) -> AnalysisResult {
        // slide the rolling window forward by one buffer
        let n = samples.len();
        self.window.copy_within(n.., 0);
        self.window[self.fft_len - n..].copy_from_slice(samples);

        for ((bin, &sample), &hann) in self.spectrum.iter_mut().zip(&self.window).zip(&self.hann) {
            *bin = Complex { re: sample * hann, im: 0.0 };
        }

        // calculate Magnitudes
        self.fft.process_with_scratch(&mut self.spectrum, &mut self.fft_scratch);
        for (magnitude, bin) in self.magnitudes.iter_mut().zip(&self.spectrum) {
            *magnitude = bin.norm();
        }

        let flux_sub_bass = band_flux(&self.magnitudes, &self.previous_magnitudes, self.sub_bass_bins.clone());

        // Adaptive threshold: median of the recent flux history. The median
        // (unlike the mean) is not dragged up by the kick frames themselves,
        // which matters at fast tempos where kicks fill much of the window.
        // The peak-relative floor keeps the gate shut for noise flicker.
        self.flux_max = (self.flux_max * config.get_flux_peak_decay()).max(flux_sub_bass);
        let threshold = median(&self.flux_history, &mut self.median_scratch) * config.get_flux_sensitivity()
            + config.get_flux_threshold_floor() * self.flux_max;

        // Gate: a threshold crossing opens the gate for KICK_OPEN_FRAMES so
        // both flux phases of the kick merge into one flash. Afterwards the
        // refractory keeps the gate shut so the kick tail cannot re-trigger.
        let sub_bass = if self.gate_open_left > 0 {
            self.gate_open_left -= 1;
            if self.gate_open_left == 0 {
                self.refractory_left = config.get_kick_refractory_frames();
            }
            flux_sub_bass
        } else if self.refractory_left > 0 {
            self.refractory_left -= 1;
            0.0
        } else if !self.flux_history.is_empty() && flux_sub_bass > threshold {
            self.gate_open_left = KICK_OPEN_FRAMES - 1;
            flux_sub_bass
        } else {
            0.0
        };

        // update history
        self.flux_history.push_back(flux_sub_bass);
        if self.flux_history.len() > config.get_flux_window_frames() as usize {
            self.flux_history.pop_front();
        }

        let bass = band_average(&self.magnitudes, self.bass_bins.clone());
        let mid = band_average(&self.magnitudes, self.mid_bins.clone());
        let high = band_average(&self.magnitudes, self.high_bins.clone());

        self.previous_magnitudes.copy_from_slice(&self.magnitudes);

        AnalysisResult { sub_bass, bass, mid, high, raw_flux: flux_sub_bass, threshold }
    }
}

/// Median of the history. `scratch` is reused so no allocation happens per frame.
fn median(values: &VecDeque<f32>, scratch: &mut Vec<f32>) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    scratch.clear();
    scratch.extend(values.iter().copied());
    // total_cmp: a NaN sample must not panic inside the audio callback
    let mid = scratch.len() / 2;
    *scratch.select_nth_unstable_by(mid, f32::total_cmp).1
}

/// FFT bins whose centre frequency lies within `[min_hz, max_hz]`.
/// Uses the same f32 arithmetic as the original per-frame check so the
/// selected bins are bit-identical.
fn band_bins(min_hz: f32, max_hz: f32, sample_rate: u32, fft_len: usize) -> Range<usize> {
    let in_band = |i: usize| {
        let bin_freq = i as f32 * sample_rate as f32 / fft_len as f32;
        bin_freq >= min_hz && bin_freq <= max_hz
    };
    let bins = fft_len / 2;
    let start = (0..bins).find(|&i| in_band(i)).unwrap_or(bins);
    let end = (start..bins).find(|&i| !in_band(i)).unwrap_or(bins);
    start..end
}

/// Positive spectral difference (half-wave rectified flux) summed over `bins`.
fn band_flux(current: &[f32], previous: &[f32], bins: Range<usize>) -> f32 {
    current[bins.clone()]
        .iter()
        .zip(&previous[bins])
        .map(|(&cur, &prev)| (cur - prev).max(0.0))
        .sum()
}

/// Mean magnitude over `bins` (0.0 for an empty band).
fn band_average(magnitudes: &[f32], bins: Range<usize>) -> f32 {
    if bins.is_empty() {
        return 0.0;
    }
    let count = bins.len();
    magnitudes[bins].iter().sum::<f32>() / count as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn band_bins_match_frequency_range() {
        // 2048-point FFT at 44.1 kHz: bin width ~21.5 Hz
        assert_eq!(band_bins(40.0, 80.0, 44100, 2048), 2..4);
        assert_eq!(band_bins(4000.0, 20000.0, 44100, 2048), 186..929);
        // band above Nyquist is empty
        assert!(band_bins(30000.0, 40000.0, 44100, 2048).is_empty());
    }

    #[test]
    fn median_ignores_nan_without_panicking() {
        let mut scratch = Vec::new();
        let values: VecDeque<f32> = [3.0, 1.0, 2.0].into_iter().collect();
        assert_eq!(median(&values, &mut scratch), 2.0);
        let with_nan: VecDeque<f32> = [1.0, f32::NAN, 2.0].into_iter().collect();
        let _ = median(&with_nan, &mut scratch);
    }
}
