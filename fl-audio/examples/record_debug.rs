//! Records the live audio analysis to a CSV without needing the DMX adapter.
//!
//! Run from the repository root, stop with Ctrl+C, then plot the recording:
//!
//! ```text
//! cargo run -p fl-audio --example record_debug
//! python3 debug_plot.py debug.csv
//! ```

use fl_audio::AudioAnalyzer;
use fl_config::loader::load_audio_config;
use fl_config::BandEnergies;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn main() {
    let path = std::env::args_os().nth(1).map_or_else(|| "debug.csv".into(), PathBuf::from);
    let config = load_audio_config(Path::new("config/audio.toml"))
        .expect("Failed to load audio config");
    let band_energies = Arc::new(Mutex::new(BandEnergies::new()));
    let _analyzer = AudioAnalyzer::new(config, band_energies, Some(&path))
        .expect("Failed to start audio input");

    println!("Recording to {}, stop with Ctrl+C", path.display());
    loop {
        std::thread::sleep(Duration::from_secs(1));
    }
}
