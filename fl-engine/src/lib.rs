use crate::drop::{DropStrobe, StrobeState};
use crate::mapping::{apply_assignment, apply_flash};
use crate::scene::Scene;
use fl_config::{AudioConfig, BandEnergies};
use fl_dmx::DmxController;
use std::sync::{Arc, Mutex};
use std::thread;
use std::thread::sleep;
use std::time::{Duration, Instant};

pub mod scene;
mod drop;
mod mapping;
mod db;

pub struct Engine {
    controller:  DmxController,
    bands: Arc<Mutex<BandEnergies>>,
    scene: Arc<Mutex<Scene>>,
    drop_strobe: DropStrobe,
    rotation_offset: usize,
    last_rotation: Instant,
}

impl Engine {
    pub fn new(controller: DmxController, bands: Arc<Mutex<BandEnergies>>, config: AudioConfig) -> Self {
        Self {
            controller,
            bands,
            scene: Arc::new(Mutex::new(Scene::default())),
            drop_strobe: DropStrobe::new(config.get_strobe_duration_frames()),
            rotation_offset: 0,
            last_rotation: Instant::now(),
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

            // Rotation
            let period_secs = self.scene.lock().unwrap().get_rotation_period_secs();
            if period_secs > 0.0 {
                let period = Duration::from_secs_f32(period_secs);
                if self.last_rotation.elapsed() >= period {
                    self.rotation_offset += 1;
                    self.last_rotation = Instant::now();
                }
            }

            let scene = self.scene.lock().unwrap();
            let strobe = self.drop_strobe.update(bands.get_drop_count(), bands.get_sub_bass());
            let strobe_is_on = strobe != StrobeState::Off && scene.get_drop_strobe();

            let assignments = scene.get_assignments();
            let n = assignments.len();
            for i in 0..n {
                let lamp = &assignments[i];
                let role = &assignments[(i + self.rotation_offset) % n];
                if strobe_is_on && lamp.get_drop_strobe() {
                    apply_flash(lamp.get_fixture(), strobe == StrobeState::Flash, &mut self.controller);
                } else {
                    apply_assignment(
                        lamp.get_fixture(),
                        role.get_color(),
                        role.get_response(),
                        &bands,
                        &mut self.controller
                    )
                }
            }
            drop(scene);
            sleep(Duration::from_millis(15))
        }
    }

    pub fn set_scene(&self, scene: Scene) {
        *self.scene.lock().unwrap() = scene;
    }
}