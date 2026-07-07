use fl_config::{AudioConfig, BandEnergies};
use std::collections::VecDeque;

pub(crate) struct DropDetector {
    energy_history: VecDeque<f32>,
    high_energy_frames: u32,
    threshold: f32,
    drop_factor: f32,
    min_high_frames: u32,
}

impl DropDetector {
    pub(crate) fn new(config: &AudioConfig) -> Self{
        Self {
            energy_history: VecDeque::new(),
            high_energy_frames: 0,
            threshold: config.get_drop_threshold(),
            drop_factor: config.get_drop_factor(),
            min_high_frames: config.get_drop_min_high_frames(),
        }
    }

    pub(crate) fn update(&mut self, bands: &BandEnergies) -> bool {
        let previous_energy = self.energy_history.back().copied();
        let energy_sum = (bands.get_sub_bass() + bands.get_bass() + bands.get_mid() + bands.get_high()) / 4.0;
        self.energy_history.push_back(energy_sum);

        // max. 64 frames in history
        if self.energy_history.len() > 64 {
            self.energy_history.pop_front();
        }

        if energy_sum > self.threshold { self.high_energy_frames += 1;}

        if let Some(prev) = previous_energy {
            if energy_sum < prev * (1.0 - self.drop_factor)
                && self.high_energy_frames >= self.min_high_frames {
                self.high_energy_frames = 0;
                return true;
            }
        }
        false
    }
}