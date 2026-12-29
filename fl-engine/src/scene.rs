use fl_config::look::MusicLook;
use fl_config::{BandEnergies, Fixture};
use std::sync::Arc;

pub struct FrequencyResponse {
    sub_bass: f32,
    bass: f32,
    mid: f32,
    high: f32,
}

impl FrequencyResponse {
    pub fn new(sub_bass: f32, bass: f32, mid: f32, high: f32) -> Self {
        Self {
            sub_bass,
            bass,
            mid,
            high,
        }
    }

    pub(crate) fn get_sub_bass(&self) -> f32 {
        self.sub_bass
    }
    pub(crate) fn get_bass(&self) -> f32 {
        self.bass
    }
    pub(crate) fn get_mid(&self) -> f32 {
        self.mid
    }
    pub(crate) fn get_high(&self) -> f32 {
        self.high
    }

    pub(crate) fn weighted_value(&self, bands: &BandEnergies) -> f32 {
        let weighted_sum = bands.get_sub_bass() * self.sub_bass
            + bands.get_bass() * self.bass
            + bands.get_mid() * self.mid
            + bands.get_high() * self.high;

        let total_weight = self.sub_bass + self.bass + self.mid + self.high;

        if total_weight == 0.0 { 0.0 } else { weighted_sum / total_weight }
    }
}

pub struct FixtureAssignment {
    fixture: Arc<Fixture>,
    color: (u8, u8, u8, u8),
    response: FrequencyResponse,
    /// This lamp takes part in the drop strobe.
    drop_strobe: bool
}

impl FixtureAssignment {
    pub fn new(fixture: Arc<Fixture>,
               color: (u8, u8, u8, u8),
               response: FrequencyResponse,
               drop_strobe: bool) -> Self {
        Self {
            fixture,
            color,
            response,
            drop_strobe,
        }
    }

    pub(crate) fn get_fixture(&self) -> &Arc<Fixture> {
        &self.fixture
    }

    pub(crate) fn get_color(&self) -> (u8, u8, u8, u8) {
        self.color
    }
    pub(crate) fn get_response(&self) -> &FrequencyResponse {
        &self.response
    }
    pub(crate) fn get_drop_strobe(&self) -> bool {
        self.drop_strobe
    }
}

pub struct Scene {
    name: String,
    assignments: Vec<FixtureAssignment>,
    rotation_period_secs: f32,
    /// Master switch for the drop strobe in this scene.
    drop_strobe: bool
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            name: "Default".into(),
            assignments: Vec::new(),
            rotation_period_secs: 0.0,
            drop_strobe: false,
        }
    }
}

impl Scene {
    pub fn new(
        name: String,
        assignments: Vec<FixtureAssignment>,
        rotation_period_secs: f32,
        drop_strobe: bool,
    ) -> Self {
        Self {
            name,
            assignments,
            rotation_period_secs,
            drop_strobe
        }
    }

    /// Hands the roles of a loaded look to the lamps in order, repeating them
    /// when there are more lamps than roles.
    pub fn from_look(look: &MusicLook, fixtures: &[Arc<Fixture>]) -> Self {
        let assignments = fixtures
            .iter()
            .zip(look.roles.iter().cycle())
            .map(|(fixture, role)| {
                let response = FrequencyResponse::new(role.sub_bass, role.bass, role.mid, role.high);
                FixtureAssignment::new(Arc::clone(fixture), role.color.into(), response, true)
            })
            .collect();
        Self::new(look.name.clone(), assignments, look.rotation_secs, look.drop_strobe)
    }

    pub(crate) fn get_name(&self) -> &String {
        &self.name
    }
    pub(crate) fn get_assignments(&self) -> &Vec<FixtureAssignment> {
        &self.assignments
    }
    pub(crate) fn get_rotation_period_secs(&self) -> f32 {
        self.rotation_period_secs
    }
    pub(crate) fn get_drop_strobe(&self) -> bool {
        self.drop_strobe
    }
}