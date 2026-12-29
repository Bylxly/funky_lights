use crate::drop::DropDetector;
use crate::mapping::{apply_assignment, apply_static};
use crate::show::{Command, Show};
use fl_config::{AudioConfig, BandEnergies};
use fl_dmx::DmxController;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub mod scene;
mod drop;
mod mapping;
mod db;
mod show;

pub use show::{EngineHandle, StaticLight};

pub struct Engine {
    controller:  DmxController,
    bands: Arc<Mutex<BandEnergies>>,
    show: Show,
    drop_detector: DropDetector,
    strobe_frames_remaining: u32,
    strobe_duration_frames: u32,
}

impl Engine {
    pub fn new(controller: DmxController, bands: Arc<Mutex<BandEnergies>>, config: AudioConfig) -> Self {
        Self {
            controller,
            bands,
            show: Show::new(),
            drop_detector: DropDetector::new(&config),
            strobe_frames_remaining: 0,
            strobe_duration_frames: config.get_strobe_duration_frames(),
        }
    }

    /// Starts sending and rendering in the background. The handle changes the
    /// show from then on; dropping it leaves the engine running.
    pub fn start(self) -> EngineHandle {
        let (sender, commands) = mpsc::channel();
        self.controller.start_send();
        thread::spawn(move || {
            self.run(commands)
        });
        EngineHandle::new(sender)
    }

    fn run(mut self, commands: Receiver<Command>) {
        loop {
            let now = Instant::now();
            for command in commands.try_iter() {
                self.show.apply(command, now);
            }
            self.show.rotate(now);

            let bands = self.bands.lock().unwrap().clone();

            // Drop detection
            let drop = self.drop_detector.update(&bands);
            if drop && self.show.music_lamps().any(|lamp| lamp.get_drop_strobe()) {
                self.strobe_frames_remaining = self.strobe_duration_frames
            }

            for (i, lamp) in self.show.lamps().iter().enumerate() {
                let fixture = lamp.get_fixture();
                if let Some(light) = self.show.static_light(i) {
                    apply_static(fixture, light, &mut self.controller);
                } else if self.strobe_frames_remaining > 0 {
                    self.controller.set_channel((fixture.get_start_address() + 7) as usize, 255);
                } else {
                    // also turns the strobe channel off again
                    let role = self.show.role(i);
                    apply_assignment(
                        fixture,
                        role.get_color(),
                        role.get_response(),
                        &bands,
                        &mut self.controller
                    )
                }
            }
            self.strobe_frames_remaining = self.strobe_frames_remaining.saturating_sub(1);
            sleep(Duration::from_millis(15))
        }
    }
}
