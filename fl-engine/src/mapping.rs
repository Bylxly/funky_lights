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

/// Full white with the lamp's own strobe at maximum speed. Same channel layout
/// as `apply_assignment`, which switches the strobe off again on the next frame.
pub(crate) fn apply_strobe(fixture: &Fixture, controller: &mut DmxController) {
    let start_address = fixture.get_start_address() as usize;

    controller.set_channels(start_address, &[255, 255, 255, 255, 255, 0, 0, 255])
}
