use serde::Deserialize;

#[derive(Deserialize)]
pub(crate) struct RawChannelDef {
    pub(crate) name: String,
    pub(crate) offset: u8,
    pub(crate) default: u8,
}

#[derive(Deserialize)]
pub(crate) struct RawFixtureProfile {
    pub(crate) name: String,
    pub(crate) channel_list: Vec<RawChannelDef>,
}

#[derive(Deserialize)]
pub(crate) struct RawFixture {
    pub(crate) label: String,
    pub(crate) start_address: u16,
    pub(crate) profile: String
}

#[derive(Deserialize)]
pub(crate) struct RawConfig {
    pub(crate) fixture_profiles: Vec<RawFixtureProfile>,
    pub(crate) fixtures: Vec<RawFixture>,
}



#[derive(Deserialize)]
pub(crate) struct RawBandConfig {
    pub(crate) min: f32,
    pub(crate) max: f32,
}

#[derive(Deserialize)]
pub(crate) struct RawAudioConfig {
    pub(crate) sample_rate: u32,
    pub(crate) buffer_size: u32,
    pub(crate) smoothing_sub_bass: f32,
    pub(crate) smoothing_bass: f32,
    pub(crate) smoothing_mid: f32,
    pub(crate) smoothing_high: f32,
    pub(crate) drop_breakdown_secs: f32,
    pub(crate) drop_kick_ratio: f32,
    pub(crate) drop_bass_ratio: f32,
    pub(crate) drop_cooldown_secs: f32,
    pub(crate) strobe_duration_frames: u32,
    pub(crate) flux_sensitivity: f32,
    pub(crate) flux_window_frames: u32,
    pub(crate) flux_peak_decay: f32,
    pub(crate) flux_threshold_floor: f32,
    pub(crate) kick_refractory_frames: u32,
    pub(crate) fft_window_frames: u32,
    pub(crate) device: String,
    pub(crate) sub_bass: RawBandConfig,
    pub(crate) bass: RawBandConfig,
    pub(crate) mid: RawBandConfig,
    pub(crate) high: RawBandConfig,
}