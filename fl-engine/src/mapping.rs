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

/// One frame of the drop strobe: full white or dark. The strobe channel of the
/// lamp stays off, because its built-in strobe cannot follow the beat.
pub(crate) fn apply_flash(fixture: &Fixture, is_lit: bool, controller: &mut DmxController) {
    let dimmer = if is_lit { 255 } else { 0 };
    let start_address = fixture.get_start_address() as usize;

    controller.set_channels(start_address, &[dimmer, 255, 255, 255, 255, 0, 0, 0])
}
