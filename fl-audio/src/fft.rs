use fl_config::AudioConfig;
use num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::collections::VecDeque;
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
        Self {
            fft,
            fft_len,
            window: vec![0.0; fft_len],
            hann,
            previous_magnitudes: vec![0.0; fft_len / 2],
            flux_history: VecDeque::new(),
            flux_max: 0.0,
            gate_open_left: 0,
            refractory_left: 0,
        }
    }

    pub(crate) fn analyze(&mut self, samples: &[f32], config: &AudioConfig) -> AnalysisResult {
        // slide the rolling window forward by one buffer
        let n = samples.len();
        self.window.copy_within(n.., 0);
        self.window[self.fft_len - n..].copy_from_slice(samples);

        let mut windowed: Vec<Complex<f32>> = self
            .window
            .iter()
            .zip(&self.hann)
            .map(|(&sample, &hann)| Complex { re: sample * hann, im: 0.0 })
            .collect();

        // calculate Magnitudes
        self.fft.process(&mut windowed);
        let magnitudes: Vec<f32> = windowed[..self.fft_len / 2].iter().map(|b| b.norm()).collect();

        let flux_sub_bass = band_flux(&magnitudes,
                                 self.previous_magnitudes.as_slice(),
                                 config.get_sub_bass().get_min(),
                                 config.get_sub_bass().get_max(),
                                 config.get_sample_rate(),
                                 self.fft_len as u32);

        // Adaptive threshold: median of the recent flux history. The median
        // (unlike the mean) is not dragged up by the kick frames themselves,
        // which matters at fast tempos where kicks fill much of the window.
        // The peak-relative floor keeps the gate shut for noise flicker.
        self.flux_max = (self.flux_max * config.get_flux_peak_decay()).max(flux_sub_bass);
        let threshold = median(&self.flux_history) * config.get_flux_sensitivity()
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

        let bass = band_average(&magnitudes,
                                config.get_bass().get_min(),
                                config.get_bass().get_max(),
                                config.get_sample_rate(),
                                self.fft_len as u32);

        let mid = band_average(&magnitudes,
                               config.get_mid().get_min(),
                               config.get_mid().get_max(),
                               config.get_sample_rate(),
                               self.fft_len as u32);

        let high = band_average(&magnitudes,
                                config.get_high().get_min(),
                                config.get_high().get_max(),
                                config.get_sample_rate(),
                                self.fft_len as u32);

        self.previous_magnitudes.copy_from_slice(&magnitudes);

        AnalysisResult { sub_bass, bass, mid, high, raw_flux: flux_sub_bass, threshold }
    }
}

fn median(values: &VecDeque<f32>) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted: Vec<f32> = values.iter().copied().collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    sorted[sorted.len() / 2]
}

fn band_flux(
    current: &[f32],
    previous: &[f32],
    min_hz: f32,
    max_hz: f32,
    sample_rate: u32,
    fft_len: u32,
) -> f32 {
    let mut sum = 0.0;
    for (i, &magnitude) in current.iter().enumerate() {
        let bin_freq = i as f32 * sample_rate as f32 / fft_len as f32;
        if bin_freq >= min_hz && bin_freq <= max_hz {
            sum += (magnitude - previous[i]).max(0.0);
        }
    }
    sum
}

fn band_average(
    magnitudes: &[f32],
    min_hz: f32,
    max_hz: f32,
    sample_rate: u32,
    fft_len: u32) -> f32 {
    let mut sum = 0.0;
    let mut count = 0;
    for (i, &magnitude) in magnitudes.iter().enumerate() {
        let bin_freq = i as f32 * sample_rate as f32 / fft_len as f32;
        if bin_freq >= min_hz && bin_freq <= max_hz {
            sum += magnitude;
            count += 1
        }
    }
    if count == 0 {0.0} else {sum / count as f32}
}
