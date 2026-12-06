use fl_audio::AudioAnalyzer;
use fl_config::loader::{load_audio_config, load_fixture_config};
use fl_config::BandEnergies;
use fl_dmx::DmxController;
use fl_engine::scene::{FixtureAssignment, FrequencyResponse, Scene};
use fl_engine::Engine;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::Duration;

fn main() {
    let (profiles, mut fixtures) = load_fixture_config(Path::new("config/fixtures.toml"))
        .expect("Failed to load fixtures");

    let audio_config = load_audio_config(Path::new("config/audio.toml"))
        .expect("Failed to load audio config");

    let band_energies = Arc::new(Mutex::new(BandEnergies::new()));
    let _analyzer = AudioAnalyzer::new(audio_config.clone(), Arc::clone(&band_energies))
        .expect("Failed to start audio input");

    let dmx_controller = unsafe { DmxController::new() }.unwrap();

    let fixture1_arc = Arc::new(fixtures.remove(0));
    //let fixture2_arc = Arc::new(fixtures.remove(0));
    //let fixture3_arc = Arc::new(fixtures.remove(0));
    //let fixture4_arc = Arc::new(fixtures.remove(0));

    let scene = Scene::new(
        "Test".into(),
        vec![
            FixtureAssignment::new(
                Arc::clone(&fixture1_arc),
                (200, 0, 0, 0),     // Rot - Sub Bass
                FrequencyResponse::new(1.0, 0.0, 0.0, 0.0),
                false
            ),
            // FixtureAssignment::new(
            //     Arc::clone(&fixture2_arc),
            //     (0, 0, 200, 0),     // Blau - Bass
            //     FrequencyResponse::new(0.0, 0.0, 0.0, 0.0),
            //     false
            // ),
            // FixtureAssignment::new(
            //     Arc::clone(&fixture3_arc),
            //     (0, 100, 0, 0),     // Grün - Mid
            //     FrequencyResponse::new(0.0, 0.0, 0.0, 0.0),
            //     false
            // ),
            // FixtureAssignment::new(
            //     Arc::clone(&fixture4_arc),
            //     (0, 0, 0, 100),     // Weiß - High
            //     FrequencyResponse::new(0.0, 0.0, 0.0, 0.0),
            //     false
            // ),
        ],
        false,
    );

    let engine = Engine::new(dmx_controller, band_energies.clone(), audio_config.clone());
    engine.set_scene(scene);
    engine.start();

    loop {
        sleep(Duration::from_millis(100))
    }
}