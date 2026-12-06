use crate::scene::FrequencyResponse;
use fl_config::{BandEnergies, Fixture};
use fl_dmx::DmxController;

pub(crate) fn apply_assignment(
    fixture: &Fixture,
    color: (u8, u8, u8, u8),
    response: &FrequencyResponse,
    bands: &BandEnergies,
    controller: &mut DmxController,
) {
    let dimmer = (response.weighted_value(bands) * 255.0) as u8;
    let (r, g, b, w) = color;
    let start_address = fixture.get_start_address() as usize;

    controller.set_channels(start_address, &[dimmer, r, g, b, w, 0, 0, 0])
}