use crate::drop::DropDetector;
use crate::mapping::apply_assignment;
use crate::scene::Scene;
use fl_config::{AudioConfig, BandEnergies};
use fl_dmx::DmxController;
use std::sync::{Arc, Mutex};
use std::thread;
use std::thread::sleep;
use std::time::Duration;

pub mod scene;
mod drop;
mod mapping;
mod db;

pub struct Engine {
    controller:  DmxController,
    bands: Arc<Mutex<BandEnergies>>,
    scene: Arc<Mutex<Scene>>,
    drop_detector: DropDetector,
    strobe_frames_remaining: u32,
    strobe_duration_frames: u32,
}

impl Engine {
    pub fn new(controller: DmxController, bands: Arc<Mutex<BandEnergies>>, config: AudioConfig) -> Self {
        Self {
            controller,
            bands,
            scene: Arc::new(Mutex::new(Scene::default())),
            drop_detector: DropDetector::new(&config),
            strobe_frames_remaining: 0,
            strobe_duration_frames: config.get_strobe_duration_frames()
        }
    }

    pub fn start(self) {
        self.controller.start_send();
        thread::spawn(move || {
            self.run()
        });
    }

    pub fn run(mut self) {
        loop {
            let bands = self.bands.lock().unwrap().clone();

            // Drop detection
            let drop = self.drop_detector.update(&bands);

            for assignment in self.scene.lock().unwrap().get_assignments() {
                if drop && assignment.get_drop_strobe() {
                    self.strobe_frames_remaining = self.strobe_duration_frames
                }
            }

            if self.strobe_frames_remaining > 0 {
                for assignment in self.scene.lock().unwrap().get_assignments().iter() {
                    self.controller.set_channel((assignment.get_fixture().get_start_address() + 7) as usize, 255);
                }
                self.strobe_frames_remaining -= 1;
                if self.strobe_frames_remaining == 0 {
                    for assignment in self.scene.lock().unwrap().get_assignments().iter() {
                        self.controller.set_channel((assignment.get_fixture().get_start_address() + 7) as usize, 0);
                    }
                }
            } else {
                for assignment in self.scene.lock().unwrap().get_assignments() {
                    apply_assignment(assignment, &self.bands.lock().unwrap(), &mut self.controller)
                }
            }
            sleep(Duration::from_millis(15))
        }
    }

    pub fn set_scene(&self, scene: Scene) {
        *self.scene.lock().unwrap() = scene;
    }
}