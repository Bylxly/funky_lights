use crate::scene::FrequencyResponse;
use crate::show::StaticLight;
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

/// A static light: fixed color and brightness, built-in programmes and strobe off.
pub(crate) fn apply_static(fixture: &Fixture, light: StaticLight, controller: &mut DmxController) {
    let (r, g, b, w) = light.color;
    let start_address = fixture.get_start_address() as usize;

    controller.set_channels(start_address, &[light.brightness, r, g, b, w, 0, 0, 0])
}
