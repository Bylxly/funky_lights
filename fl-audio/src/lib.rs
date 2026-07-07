use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use fl_config::{AudioConfig, BandEnergies};
use std::sync::{Arc, Mutex};

mod fft;
mod norm;
mod pipeline;

pub use pipeline::{FrameOutput, Pipeline};

pub struct AudioAnalyzer {
    band_energies: Arc<Mutex<BandEnergies>>,
    sample_buffer: Arc<Mutex<Vec<f32>>>,
    _stream: cpal::Stream,
}

impl AudioAnalyzer {
    //TODO: Write comments
    pub fn new(config: AudioConfig, band_energies: Arc<Mutex<BandEnergies>>) -> Self {
        let host = cpal::default_host();
        let device = host.default_input_device().expect("No input device");
        let config_stream = device.default_input_config().expect("No default config").config();

        let sample_buffer = Arc::new(Mutex::new(Vec::new()));

        let sample_buffer_clone = Arc::clone(&sample_buffer);
        let band_energies_clone = Arc::clone(&band_energies);
        let buffer_size = config.get_buffer_size() as usize;
        let mut pipeline = Pipeline::new(config);

        let data_callback = move |data: &[f32], _: &cpal::InputCallbackInfo| {
            let mut buffer = sample_buffer_clone.lock().unwrap();
            buffer.extend_from_slice(data);

            while buffer.len() >= buffer_size {
                let samples: Vec<f32> = buffer.drain(..buffer_size).collect();
                let frame = pipeline.process_frame(&samples);
                band_energies_clone.lock().unwrap().update(
                    frame.sub_bass,
                    frame.bass,
                    frame.mid,
                    frame.high,
                );
            }
        };

        let error_callback = |err| eprintln!("Audio error: {}", err);

        let stream = device.build_input_stream(&config_stream, data_callback, error_callback, None).unwrap();
        stream.play().unwrap();

        Self {
            band_energies: Arc::clone(&band_energies),
            sample_buffer,
            _stream: stream,
        }
    }
}
