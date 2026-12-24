mod raw;
mod convert;
pub mod loader;

use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("'{type_name}' name cannot be empty")]
    EmptyName {type_name: &'static str},

    #[error("Fixture '{fixture}' has invalid address: {address}")]
    InvalidAddress {fixture: String, address: u16},

    #[error("Fixture '{fixture}' references unknown profile '{profile}'")]
    UnknownProfile {fixture: String, profile: String},

    #[error("Address conflict between '{fixture_a}' and '{fixture_b}'")]
    AddressConflict {fixture_a: String, fixture_b: String},

    #[error("IO error: {0}")]
    IoError(#[from] std::io::Error),

    #[error("TOML parse error: {0}")]
    TomlError(#[from] toml::de::Error),


    #[error("Band '{band}' has invalid band range")]
    InvalidBandRange{band: String},

    #[error("Value '{field}' is invalid. Reason: '{reason}'")]
    InvalidValue {field: String, reason: String}
}

pub struct ChannelDef {
    pub name: String,
    pub offset: u8,
    pub default: u8,
}

impl ChannelDef {
    pub fn new(name: &str, offset: u8, default: u8) -> Result<Self, ConfigError> {
        if name.is_empty() {return Err(ConfigError::EmptyName{type_name: "ChannelDef"})};

        Ok (Self {
            name: name.into(),
            offset,
            default
        })
    }
}

pub struct FixtureProfile {
    pub name: String,
    channel_list: Vec<ChannelDef>,
}

impl FixtureProfile {
    pub fn new(name: &str, channel_list: Vec<ChannelDef>) -> Result<Self, ConfigError> {
        if name.is_empty() {return Err(ConfigError::EmptyName {type_name: "FixtureProfile"})}

        Ok(Self {
            name: name.into(),
            channel_list,
        })
    }

    pub fn channels(&self) -> &[ChannelDef] {
        &self.channel_list
    }
}

pub struct Fixture {
    pub label: String,
    start_address: u16,
    profile: Arc<FixtureProfile>
}

impl Fixture {
    pub fn new(label: &str, start_address: u16, profile: Arc<FixtureProfile>) -> Result<Self, ConfigError> {
        if label.is_empty() {return Err(ConfigError::EmptyName {type_name: "Fixture"})}
        if start_address > 512 || start_address == 0 {
            return Err(ConfigError::InvalidAddress { fixture: label.to_string(), address: start_address })
        }

        Ok(Self{
            label: label.into(),
            start_address,
            profile
        })
    }

    pub fn get_start_address(&self) -> u16 {
        self.start_address
    }

    pub fn get_profile(&self) -> &FixtureProfile {
        &self.profile
    }
}


#[derive(Clone)]
pub struct BandEnergies {
    sub_bass: f32,
    bass: f32,
    mid: f32,
    high: f32,
    // Counts up instead of being a flag: the light engine polls at its own
    // rate and would otherwise miss a drop or see it twice.
    drop_count: u32,
}

impl BandEnergies {
    pub fn new() -> Self {
        Self{
            sub_bass: 0f32,
            bass: 0f32,
            mid: 0f32,
            high: 0f32,
            drop_count: 0,
        }
    }

    pub fn update(&mut self, sub_bass: f32, bass: f32, mid: f32, high: f32) {
        self.sub_bass = sub_bass;
        self.bass = bass;
        self.mid = mid;
        self.high = high;
    }

    pub fn count_drop(&mut self) {
        self.drop_count = self.drop_count.wrapping_add(1);
    }

    /// Number of drops since the start; a changed value means a new drop.
    pub fn get_drop_count(&self) -> u32 {
        self.drop_count
    }

    pub fn get_sub_bass(&self) -> f32 {
        self.sub_bass
    }

    pub fn get_bass(&self) -> f32 {
        self.bass
    }

    pub fn get_mid(&self) -> f32 {
        self.mid
    }

    pub fn get_high(&self) -> f32 {
        self.high
    }
}

#[derive(Clone)]
pub struct BandConfig {
    min: f32,
    max: f32,
}

impl BandConfig {
    pub fn new(min: f32, max: f32) -> Self {
        Self{ min, max }
    }

    pub fn get_min(&self) -> f32 {
        self.min
    }

    pub fn get_max(&self) -> f32 {
        self.max
    }
}

#[derive(Clone)]
pub struct AudioConfig {
    sample_rate: u32,
    buffer_size: u32,
    smoothing_sub_bass: f32,
    smoothing_bass: f32,
    smoothing_mid: f32,
    smoothing_high: f32,
    drop_breakdown_secs: f32,
    drop_kick_ratio: f32,
    drop_bass_ratio: f32,
    drop_cooldown_secs: f32,
    strobe_duration_frames: u32,
    flux_sensitivity: f32,
    flux_window_frames: u32,
    flux_peak_decay: f32,
    flux_threshold_floor: f32,
    kick_refractory_frames: u32,
    fft_window_frames: u32,
    device: String,
    sub_bass: BandConfig,
    bass: BandConfig,
    mid: BandConfig,
    high: BandConfig,
}

impl AudioConfig {
    pub fn new(
        sample_rate: u32,
        buffer_size: u32,
        smoothing_sub_bass: f32,
        smoothing_bass: f32,
        smoothing_mid: f32,
        smoothing_high: f32,
        drop_breakdown_secs: f32,
        drop_kick_ratio: f32,
        drop_bass_ratio: f32,
        drop_cooldown_secs: f32,
        strobe_duration_frames: u32,
        flux_sensitivity: f32,
        flux_window_frames: u32,
        flux_peak_decay: f32,
        flux_threshold_floor: f32,
        kick_refractory_frames: u32,
        fft_window_frames: u32,
        device: String,
        sub_bass: BandConfig,
        bass: BandConfig,
        mid: BandConfig,
        high: BandConfig) -> Self {
        Self{
            sample_rate,
            buffer_size,
            smoothing_sub_bass,
            smoothing_bass,
            smoothing_mid,
            smoothing_high,
            drop_breakdown_secs,
            drop_kick_ratio,
            drop_bass_ratio,
            drop_cooldown_secs,
            strobe_duration_frames,
            flux_sensitivity,
            flux_window_frames,
            flux_peak_decay,
            flux_threshold_floor,
            kick_refractory_frames,
            fft_window_frames,
            device,
            sub_bass,
            bass,
            mid,
            high
        }
    }

    pub fn get_sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Overrides the configured sample rate, e.g. when the audio device
    /// only runs at a different rate than `audio.toml` asks for.
    pub fn set_sample_rate(&mut self, sample_rate: u32) {
        self.sample_rate = sample_rate;
    }

    pub fn get_buffer_size(&self) -> u32 {
        self.buffer_size
    }

    pub fn get_smoothing_sub_bass(&self) -> f32 {
        self.smoothing_sub_bass
    }

    pub fn get_smoothing_bass(&self) -> f32 {
        self.smoothing_bass
    }

    pub fn get_smoothing_mid(&self) -> f32 {
        self.smoothing_mid
    }

    pub fn get_smoothing_high(&self) -> f32 {
        self.smoothing_high
    }

    pub fn get_drop_breakdown_secs(&self) -> f32 {
        self.drop_breakdown_secs
    }

    pub fn get_drop_kick_ratio(&self) -> f32 {
        self.drop_kick_ratio
    }

    pub fn get_drop_bass_ratio(&self) -> f32 {
        self.drop_bass_ratio
    }

    pub fn get_drop_cooldown_secs(&self) -> f32 {
        self.drop_cooldown_secs
    }

    pub fn get_strobe_duration_frames(&self) -> u32 {
        self.strobe_duration_frames
    }

    pub fn get_flux_sensitivity(&self) -> f32 {
        self.flux_sensitivity
    }

    pub fn get_flux_window_frames(&self) -> u32 {
        self.flux_window_frames
    }

    pub fn get_flux_peak_decay(&self) -> f32 {
        self.flux_peak_decay
    }

    pub fn get_flux_threshold_floor(&self) -> f32 {
        self.flux_threshold_floor
    }

    pub fn get_kick_refractory_frames(&self) -> u32 {
        self.kick_refractory_frames
    }

    pub fn get_fft_window_frames(&self) -> u32 {
        self.fft_window_frames
    }

    pub fn get_device(&self) -> &str {
        &self.device
    }

    pub fn get_sub_bass(&self) -> &BandConfig {
        &self.sub_bass
    }

    pub fn get_bass(&self) -> &BandConfig {
        &self.bass
    }

    pub fn get_mid(&self) -> &BandConfig {
        &self.mid
    }

    pub fn get_high(&self) -> &BandConfig {
        &self.high
    }
}