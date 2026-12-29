use fl_audio::AudioAnalyzer;
use fl_config::BandEnergies;
use fl_config::loader::{load_audio_config, load_fixture_config};
use fl_dmx::DmxController;
use fl_engine::Engine;
use fl_engine::scene::{FixtureAssignment, FrequencyResponse, Scene};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

mod manual;
mod portal;

fn main() {
    if std::env::args().skip(1).eq(["--manual"]) {
        return run_manual();
    }

    let debug_csv = parse_debug_csv(std::env::args().skip(1)).unwrap_or_else(|err| {
        eprintln!("{err}\nUsage: funky_lights [--manual | --debug-csv [PATH]]");
        std::process::exit(2);
    });

    let (profiles, mut fixtures) = load_fixture_config(Path::new("config/fixtures.toml"))
        .expect("Failed to load fixtures");

    let audio_config = load_audio_config(Path::new("config/audio.toml"))
        .expect("Failed to load audio config");

    let band_energies = Arc::new(Mutex::new(BandEnergies::new()));
    let _analyzer = AudioAnalyzer::new(audio_config.clone(), Arc::clone(&band_energies), debug_csv.as_deref())
        .expect("Failed to start audio input");

    let dmx_controller = unsafe { DmxController::new() }.unwrap();

    let labels = fixtures.iter().map(|fixture| fixture.label.clone()).collect();

    let fixture1_arc = Arc::new(fixtures.remove(0));
    let fixture2_arc = Arc::new(fixtures.remove(0));
    let fixture3_arc = Arc::new(fixtures.remove(0));
    let fixture4_arc = Arc::new(fixtures.remove(0));

    let scene = Scene::new(
        "Test".into(),
        vec![
            FixtureAssignment::new(
                Arc::clone(&fixture1_arc),
                (200, 0, 0, 0),     // Rot - Sub Bass
                FrequencyResponse::new(1.0, 0.0, 0.0, 0.0),
                true
            ),
            FixtureAssignment::new(
                Arc::clone(&fixture2_arc),
                (0, 0, 100, 0),     // Blau - Bass
                FrequencyResponse::new(0.0, 0.3, 0.0, 0.0),
                true
            ),
            FixtureAssignment::new(
                Arc::clone(&fixture3_arc),
                //(0, 100, 0, 0),     // Grün - Mid
                (200, 0, 0, 0),     // Rot - Sub Bass
                FrequencyResponse::new(1.0, 0.0, 0.0, 0.0),
                true
            ),
            FixtureAssignment::new(
                Arc::clone(&fixture4_arc),
                (100, 0, 50, 0),     // Weiß - High
                FrequencyResponse::new(0.0, 0.0, 0.0, 0.3),
                true
            ),
        ],
        true,   // Drop-Strobe für die ganze Szene
    );

    let engine = Engine::new(dmx_controller, band_energies.clone(), audio_config.clone());
    let handle = engine.start();
    handle.set_scene(scene);

    // The show goes on without the portal, for example when its port is taken.
    if let Err(err) = portal::run(labels, handle) {
        eprintln!("Portal stopped: {err}");
    }
    loop {
        thread::park()
    }
}

/// Steady light for aiming the lamps. Needs the DMX adapter, but no audio input.
fn run_manual() {
    let (_, fixtures) = load_fixture_config(Path::new("config/fixtures.toml"))
        .expect("Failed to load fixtures");
    let dmx_controller = unsafe { DmxController::new() }.expect("Failed to open DMX adapter");
    manual::run(dmx_controller, &fixtures).expect("Failed to read input");
}

/// Reads the command line: `--debug-csv [PATH]` turns on the pipeline log.
/// Without PATH the log goes to `debug.csv`, where `debug_plot.py` looks for it.
fn parse_debug_csv(args: impl Iterator<Item = String>) -> Result<Option<PathBuf>, String> {
    let mut args = args.peekable();
    let mut debug_csv = None;
    while let Some(arg) = args.next() {
        if arg != "--debug-csv" {
            return Err(format!("unknown argument '{arg}'"));
        }
        let path = args.next_if(|next| !next.starts_with('-'));
        debug_csv = Some(path.unwrap_or_else(|| "debug.csv".into()).into());
    }
    Ok(debug_csv)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Option<PathBuf>, String> {
        parse_debug_csv(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn debug_csv_is_off_by_default() {
        assert_eq!(parse(&[]), Ok(None));
    }

    #[test]
    fn debug_csv_uses_default_path_unless_one_is_given() {
        assert_eq!(parse(&["--debug-csv"]), Ok(Some("debug.csv".into())));
        assert_eq!(parse(&["--debug-csv", "kick.csv"]), Ok(Some("kick.csv".into())));
    }

    #[test]
    fn unknown_arguments_are_named_in_the_error() {
        assert!(parse(&["--debug-cvs"]).unwrap_err().contains("--debug-cvs"));
        assert!(parse(&["--debug-csv", "a.csv", "b.csv"]).unwrap_err().contains("b.csv"));
    }
}
