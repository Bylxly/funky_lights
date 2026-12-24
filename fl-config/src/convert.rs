use crate::raw::*;
use crate::ConfigError::{InvalidBandRange, InvalidValue};
use crate::{AudioConfig, BandConfig, ChannelDef, ConfigError, FixtureProfile};

impl TryFrom<RawChannelDef> for ChannelDef {
    type Error = ConfigError;

    fn try_from(value: RawChannelDef) -> Result<Self, Self::Error> {
        ChannelDef::new(&value.name, value.offset, value.default)
    }
}

impl TryFrom<RawFixtureProfile> for FixtureProfile {
    type Error = ConfigError;

    fn try_from(value: RawFixtureProfile) -> Result<Self, Self::Error> {
        FixtureProfile::new(&value.name,
                            value.channel_list
                                .into_iter()
                                .map(|c| ChannelDef::try_from(c))
                                .collect::<Result<Vec<_>, _>>()?)
    }
}



impl TryFrom<RawAudioConfig> for AudioConfig {
    type Error = ConfigError;

    fn try_from(value: RawAudioConfig) -> Result<Self, Self::Error> {
        for (name, band) in [
            ("sub_bass", &value.sub_bass),
            ("bass",     &value.bass),
            ("mid",      &value.mid),
            ("high",     &value.high),
        ] {
            if band.min >= band.max || band.min < 0.0 {
                return Err(InvalidBandRange { band: name.to_string() })
            }
        }

        if value.sample_rate == 0 {
            return Err(InvalidValue {field: "sample_rate".into(),
                reason: "needs to be greater than 0".into()});
        }

        if value.buffer_size == 0 {
            return Err(InvalidValue {field: "buffer_size".into(),
                reason: "needs to be greater than 0".into()});
        }
        
        if value.smoothing_sub_bass > 1.0 || value.smoothing_sub_bass < 0.0 {
            return Err(InvalidValue {field: "smoothing_sub_bass".into(),
                reason: "needs to be between 0.0 and 1.0".into()})
        }

        if value.smoothing_bass > 1.0 || value.smoothing_bass < 0.0 {
            return Err(InvalidValue {field: "smoothing_bass".into(),
                reason: "needs to be between 0.0 and 1.0".into()})
        }

        if value.smoothing_mid > 1.0 || value.smoothing_mid < 0.0 {
            return Err(InvalidValue {field: "smoothing_mid".into(),
                reason: "needs to be between 0.0 and 1.0".into()})
        }

        if value.smoothing_high > 1.0 || value.smoothing_high < 0.0 {
            return Err(InvalidValue {field: "smoothing_high".into(),
                reason: "needs to be between 0.0 and 1.0".into()})
        }
        
        if !(value.drop_breakdown_secs > 0.0 && value.drop_breakdown_secs <= 30.0) {
            return Err(InvalidValue {field: "drop_breakdown_secs".into(),
                reason: "needs to be between 0.0 (exclusive) and 30.0".into()});
        }

        if !(value.drop_kick_ratio >= 1.0) {
            return Err(InvalidValue {field: "drop_kick_ratio".into(),
                reason: "needs to be at least 1.0".into()});
        }

        if !(value.drop_bass_ratio >= 1.0) {
            return Err(InvalidValue {field: "drop_bass_ratio".into(),
                reason: "needs to be at least 1.0".into()});
        }

        if !(value.drop_cooldown_secs >= 0.0) {
            return Err(InvalidValue {field: "drop_cooldown_secs".into(),
                reason: "needs to be at least 0.0".into()});
        }

        if value.strobe_duration_frames == 0 {
            return Err(InvalidValue {field: "strobe_duration_frames".into(),
                reason: "needs to be greater than 0".into()});
        }

        if value.flux_sensitivity <= 0.0 {
            return Err(InvalidValue {field: "flux_sensitivity".into(),
                reason: "needs to be greater than 0".into()});
        }

        if value.flux_window_frames == 0 {
            return Err(InvalidValue {field: "flux_window_frames".into(),
                reason: "needs to be greater than 0".into()});
        }

        if value.flux_peak_decay <= 0.0 || value.flux_peak_decay > 1.0 {
            return Err(InvalidValue {field: "flux_peak_decay".into(),
                reason: "needs to be between 0.0 (exclusive) and 1.0".into()});
        }

        if value.fft_window_frames == 0 {
            return Err(InvalidValue {field: "fft_window_frames".into(),
                reason: "needs to be greater than 0".into()});
        }

        if value.flux_threshold_floor < 0.0 || value.flux_threshold_floor > 1.0 {
            return Err(InvalidValue {field: "flux_threshold_floor".into(),
                reason: "needs to be between 0.0 and 1.0".into()});
        }

        Ok(AudioConfig::new(
            value.sample_rate,
            value.buffer_size,
            value.smoothing_sub_bass,
            value.smoothing_bass,
            value.smoothing_mid,
            value.smoothing_high,
            value.drop_breakdown_secs,
            value.drop_kick_ratio,
            value.drop_bass_ratio,
            value.drop_cooldown_secs,
            value.strobe_duration_frames,
            value.flux_sensitivity,
            value.flux_window_frames,
            value.flux_peak_decay,
            value.flux_threshold_floor,
            value.kick_refractory_frames,
            value.fft_window_frames,
            value.device,
            BandConfig::new(value.sub_bass.min, value.sub_bass.max),
            BandConfig::new(value.bass.min, value.bass.max),
            BandConfig::new(value.mid.min, value.mid.max),
            BandConfig::new(value.high.min, value.high.max),
        ))
    }
}