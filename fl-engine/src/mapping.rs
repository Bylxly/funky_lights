use crate::scene::FixtureAssignment;
use fl_config::BandEnergies;
use fl_dmx::DmxController;

pub(crate) fn apply_assignment(
    assignment: &FixtureAssignment,
    bands: &BandEnergies,
    controller: &mut DmxController,
) {
    let dimmer = (assignment.get_response().weighted_value(bands) * 255.0) as u8;
    let (r, g, b, w) = assignment.get_color();
    let start_address = assignment.get_fixture().get_start_address() as usize;

    controller.set_channels(start_address, &[dimmer, r, g, b, w, 0, 0, 0])
}