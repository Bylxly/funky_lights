use crate::drop::{DropStrobe, StrobeState};
use crate::mapping::{apply_assignment, apply_flash, apply_static};
use crate::show::{Command, Show};
use fl_config::{AudioConfig, BandEnergies};
use fl_dmx::DmxController;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub mod scene;
mod ambience;
mod drop;
mod mapping;
mod show;

pub use show::{EngineHandle, LampLight, StaticLight};

pub struct Engine {
    controller:  DmxController,
    bands: Arc<Mutex<BandEnergies>>,
    show: Show,
    drop_strobe: DropStrobe,
}

impl Engine {
    pub fn new(controller: DmxController, bands: Arc<Mutex<BandEnergies>>, config: AudioConfig) -> Self {
        Self {
            controller,
            bands,
            show: Show::new(),
            drop_strobe: DropStrobe::new(config.get_strobe_duration_frames()),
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

            let strobe = self.drop_strobe.update(bands.get_drop_count(), bands.get_sub_bass());
            let strobe_is_on = strobe != StrobeState::Off && self.show.has_drop_strobe();

            for (i, lamp) in self.show.lamps().iter().enumerate() {
                let fixture = lamp.get_fixture();
                if let Some(light) = self.show.own_light(i, now) {
                    apply_static(fixture, light, &mut self.controller);
                } else if strobe_is_on && lamp.get_drop_strobe() {
                    apply_flash(fixture, strobe == StrobeState::Flash, &mut self.controller);
                } else {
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
            sleep(Duration::from_millis(15))
        }
    }
}
