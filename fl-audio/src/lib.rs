use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SampleFormat, StreamConfig};
use fl_config::{AudioConfig, BandEnergies};
use std::path::Path;
use std::sync::{Arc, Mutex};

mod debug_csv;
mod drop;
mod fft;
mod norm;
mod pipeline;

use debug_csv::DebugCsv;
pub use pipeline::{FrameOutput, Pipeline};

/// Errors while opening the audio input.
#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("no audio input device available")]
    NoInputDevice,
    #[error("could not query input device: {0}")]
    Devices(#[from] cpal::DevicesError),
    #[error("could not query supported input configs: {0}")]
    SupportedConfigs(#[from] cpal::SupportedStreamConfigsError),
    #[error("could not query default input config: {0}")]
    DefaultConfig(#[from] cpal::DefaultStreamConfigError),
    #[error("could not build input stream: {0}")]
    BuildStream(#[from] cpal::BuildStreamError),
    #[error("could not start input stream: {0}")]
    PlayStream(#[from] cpal::PlayStreamError),
    #[error("could not create debug CSV: {0}")]
    DebugCsv(#[from] std::io::Error),
}

/// Live audio analysis: captures the input device via cpal, runs every
/// `buffer_size` samples through the [`Pipeline`] and publishes the result
/// to the shared [`BandEnergies`] the light engine reads.
///
/// The analysis runs as long as this value is alive; dropping it stops the stream.
pub struct AudioAnalyzer {
    _stream: cpal::Stream,
}

impl AudioAnalyzer {
    /// Opens the input device named in `config` (`"default"` = system default),
    /// preferring a mono/stereo f32 stream at the configured sample rate.
    /// Multi-channel input is downmixed to mono before analysis. If the device
    /// cannot run at the configured rate, its own rate is used for the
    /// frequency-bin mapping and a warning is printed.
    ///
    /// With `debug_csv` set, every pipeline stage is logged to that file
    /// (overwriting it), one row per frame, for `debug_plot.py`.
    pub fn new(
        mut config: AudioConfig,
        band_energies: Arc<Mutex<BandEnergies>>,
        debug_csv: Option<&Path>,
    ) -> Result<Self, AudioError> {
        let host = cpal::default_host();
        let device = select_device(&host, config.get_device())?;
        let stream_config = select_stream_config(&device, config.get_sample_rate())?;

        let channels = stream_config.channels.max(1) as usize;
        if stream_config.sample_rate != config.get_sample_rate() {
            eprintln!(
                "Audio: device does not support {} Hz, analysing at {} Hz instead \
                 (frame-based kick parameters were tuned for {} Hz)",
                config.get_sample_rate(),
                stream_config.sample_rate,
                config.get_sample_rate()
            );
            config.set_sample_rate(stream_config.sample_rate);
        }

        let buffer_size = config.get_buffer_size() as usize;
        let frame_seconds = buffer_size as f64 / stream_config.sample_rate as f64;
        let mut debug_csv = debug_csv
            .map(|path| DebugCsv::create(path, frame_seconds))
            .transpose()?;
        let mut pipeline = Pipeline::new(config);
        // Owned by the callback; capacity reserved up front so the realtime
        // thread normally does not allocate.
        let mut mono: Vec<f32> = Vec::with_capacity(buffer_size * 4);
        let mut pending = 0usize;

        let data_callback = move |data: &[f32], _: &cpal::InputCallbackInfo| {
            // Interleaved frames -> mono. Treating interleaved stereo as mono
            // would halve every frequency and break the band mapping.
            downmix_into(data, channels, &mut mono);

            while mono.len() - pending >= buffer_size {
                let frame = pipeline.process_frame(&mono[pending..pending + buffer_size]);
                pending += buffer_size;
                {
                    let mut band_energies = band_energies.lock().unwrap();
                    band_energies.update(frame.sub_bass, frame.bass, frame.mid, frame.high);
                    if frame.is_drop {
                        band_energies.count_drop();
                    }
                }
                if let Some(debug_csv) = &mut debug_csv {
                    debug_csv.record(&frame);
                }
            }
            // drop the consumed samples, keep the incomplete remainder
            mono.drain(..pending);
            pending = 0;
        };

        let error_callback = |err| eprintln!("Audio error: {err}");

        let stream = device.build_input_stream(&stream_config, data_callback, error_callback, None)?;
        stream.play()?;

        Ok(Self { _stream: stream })
    }
}

/// Finds the input device by (partial) name; falls back to the system
/// default with a warning so a typo in `audio.toml` does not kill the show.
fn select_device(host: &cpal::Host, name: &str) -> Result<Device, AudioError> {
    if !name.is_empty() && name != "default" {
        let found = host.input_devices()?.find(|device| {
            device
                .description()
                .map(|desc| desc.name() == name || desc.name().contains(name))
                .unwrap_or(false)
        });
        match found {
            Some(device) => return Ok(device),
            None => eprintln!("Audio: input device '{name}' not found, using default input"),
        }
    }
    host.default_input_device().ok_or(AudioError::NoInputDevice)
}

/// Prefers an f32 config that supports `sample_rate`, with the fewest channels
/// (mono/stereo instead of e.g. an 8-channel interface). Falls back to the
/// device's default config.
fn select_stream_config(device: &Device, sample_rate: u32) -> Result<StreamConfig, AudioError> {
    let best = device
        .supported_input_configs()?
        .filter(|range| range.sample_format() == SampleFormat::F32)
        .filter_map(|range| range.try_with_sample_rate(sample_rate))
        .min_by_key(|config| config.channels());
    match best {
        Some(config) => Ok(config.config()),
        None => Ok(device.default_input_config()?.config()),
    }
}

/// Appends interleaved multi-channel `data` to `mono` as the per-frame channel average.
fn downmix_into(data: &[f32], channels: usize, mono: &mut Vec<f32>) {
    mono.extend(
        data.chunks_exact(channels)
            .map(|frame| frame.iter().sum::<f32>() / channels as f32),
    );
}

#[cfg(test)]
mod tests {
    use super::downmix_into;

    #[test]
    fn downmix_averages_interleaved_channels() {
        let mut mono = Vec::new();
        downmix_into(&[1.0, 0.0, 0.5, 0.5, -1.0, 1.0], 2, &mut mono);
        assert_eq!(mono, vec![0.5, 0.5, 0.0]);
        downmix_into(&[0.25, -0.25], 1, &mut mono);
        assert_eq!(mono, vec![0.5, 0.5, 0.0, 0.25, -0.25]);
    }
}
