use fl_config::AudioConfig;

use crate::drop::DropDetector;
use crate::fft::SpectralAnalyzer;
use crate::norm::Normalizer;

/// All stages of one processed frame, from raw flux to the value sent to the lamps.
/// The intermediate stages are exposed so the offline test harness can log and
/// evaluate every step of the pipeline.
#[derive(Clone, Copy)]
pub struct FrameOutput {
    pub sub_bass: f32,
    pub bass: f32,
    pub mid: f32,
    pub high: f32,

    /// Raw spectral flux in the sub-bass band, before any gating.
    pub raw_flux: f32,
    /// Adaptive threshold the flux was compared against.
    pub threshold: f32,
    /// Flux after threshold gating (0.0 if below threshold).
    pub gated_flux: f32,
    /// Gated flux after normalization, before the envelope follower.
    pub normalized_flux: f32,

    /// Mean FFT magnitude of the other bands, before normalization.
    pub raw_bass: f32,
    pub raw_mid: f32,
    pub raw_high: f32,

    /// True on the one frame where kick and bass come back after a breakdown.
    pub is_drop: bool,
}

/// Offline-capable analysis pipeline: windowing, FFT, band extraction,
/// kick detection and normalization. `AudioAnalyzer` feeds it from the
/// live cpal stream; the test harness feeds it synthetic signals.
pub struct Pipeline {
    config: AudioConfig,
    analyzer: SpectralAnalyzer,
    normalizer: Normalizer,
    drop_detector: DropDetector,
}

impl Pipeline {
    pub fn new(config: AudioConfig) -> Self {
        let analyzer = SpectralAnalyzer::new(&config);
        let normalizer = Normalizer::new(&config);
        let drop_detector = DropDetector::new(&config);
        Self { config, analyzer, normalizer, drop_detector }
    }

    pub fn buffer_size(&self) -> usize {
        self.config.get_buffer_size() as usize
    }

    /// Process exactly one frame of `buffer_size` samples.
    pub fn process_frame(&mut self, samples: &[f32]) -> FrameOutput {
        let analysis = self.analyzer.analyze(samples, &self.config);
        let (sub_bass, bass, mid, high, normalized_flux) = self.normalizer.process(
            analysis.sub_bass,
            analysis.bass,
            analysis.mid,
            analysis.high,
        );
        let is_drop = self.drop_detector.process(
            analysis.raw_flux,
            analysis.sub_bass > 0.0,
            analysis.bass,
            analysis.mid,
        );
        FrameOutput {
            sub_bass,
            bass,
            mid,
            high,
            raw_flux: analysis.raw_flux,
            threshold: analysis.threshold,
            gated_flux: analysis.sub_bass,
            normalized_flux,
            raw_bass: analysis.bass,
            raw_mid: analysis.mid,
            raw_high: analysis.high,
            is_drop,
        }
    }
}
