//! Calculates what an ambience shows on a lamp at a moment.

use crate::show::StaticLight;
use fl_config::ambience::{Ambience, Effect};
use std::time::Duration;

/// A flickering lamp never gets darker than this part of its brightness.
const DARKEST: f32 = 0.4;

/// `running` is the time since the ambience started. The brightness is the one
/// set for the lamp, which a flicker only goes below.
pub(crate) fn light_at(
    ambience: &Ambience,
    lamp: usize,
    lamp_count: usize,
    running: Duration,
    brightness: u8,
) -> StaticLight {
    let cycles = running.as_secs_f64() / ambience.cycle_secs as f64;
    let colors = &ambience.colors;
    match ambience.effect {
        Effect::Flow => {
            let shift = ambience.spread as f64 * lamp as f64 / lamp_count.max(1) as f64;
            let position = (cycles + shift).fract() * colors.len() as f64;
            let index = position as usize % colors.len();
            let next = (index + 1) % colors.len();
            StaticLight { color: mix(colors[index], colors[next], position.fract() as f32), brightness }
        }
        Effect::Flicker => {
            let level = 0.65 * noise(lamp as u64 * 2, cycles) + 0.35 * noise(lamp as u64 * 2 + 1, cycles * 3.0);
            let position = level * (colors.len() - 1) as f32;
            let index = position as usize;
            let next = (index + 1).min(colors.len() - 1);
            let dimmed = brightness as f32 * (DARKEST + (1.0 - DARKEST) * level);
            StaticLight {
                color: mix(colors[index], colors[next], position.fract()),
                brightness: dimmed.round() as u8,
            }
        }
    }
}

fn mix(from: [u8; 4], to: [u8; 4], share: f32) -> (u8, u8, u8, u8) {
    let part = |i: usize| (from[i] as f32 + (to[i] as f32 - from[i] as f32) * share).round() as u8;
    (part(0), part(1), part(2), part(3))
}

/// Random but smooth, from 0 to 1: a new random value at each whole `time`,
/// with a soft curve between them. Each `track` has values of its own.
fn noise(track: u64, time: f64) -> f32 {
    let step = time as u64;
    let share = time.fract() as f32;
    let soft = share * share * (3.0 - 2.0 * share);
    let (from, to) = (random(track, step), random(track, step + 1));
    from + (to - from) * soft
}

/// The same value from 0 to 1 for the same input (SplitMix64).
fn random(track: u64, step: u64) -> f32 {
    let mut bits = (track << 48 ^ step).wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    bits = (bits ^ bits >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    bits = (bits ^ bits >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((bits ^ bits >> 31) >> 40) as f32 / (1u64 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use fl_config::ambience::load_ambiences;
    use std::path::Path;

    /// One engine frame.
    const FRAME: Duration = Duration::from_millis(15);

    fn flow(spread: f32) -> Ambience {
        Ambience {
            name: "Flow".into(),
            effect: Effect::Flow,
            cycle_secs: 20.0,
            spread,
            colors: vec![[200, 0, 0, 0], [0, 100, 0, 0]],
        }
    }

    fn color(ambience: &Ambience, lamp: usize, secs: u64) -> (u8, u8, u8, u8) {
        light_at(ambience, lamp, 4, Duration::from_secs(secs), 255).color
    }

    #[test]
    fn flow_goes_through_the_colors_and_back_to_the_first() {
        let flow = flow(0.0);
        assert_eq!(color(&flow, 0, 0), (200, 0, 0, 0));
        assert_eq!(color(&flow, 0, 5), (100, 50, 0, 0));
        assert_eq!(color(&flow, 0, 10), (0, 100, 0, 0));
        assert_eq!(color(&flow, 0, 15), (100, 50, 0, 0));
        assert_eq!(color(&flow, 0, 20), (200, 0, 0, 0));
        assert_eq!(color(&flow, 3, 5), color(&flow, 0, 5));
    }

    #[test]
    fn spread_lamps_follow_each_other() {
        let flow = flow(1.0);
        assert_eq!(color(&flow, 1, 0), color(&flow, 0, 5));
        assert_eq!(color(&flow, 3, 0), color(&flow, 0, 15));
    }

    #[test]
    fn flicker_moves_and_differs_between_lamps_but_never_goes_dark() {
        let fire = &shipped()[0];
        assert_eq!(fire.effect, Effect::Flicker);
        let levels = |lamp| -> Vec<u8> {
            (0..4000).map(|frame| light_at(fire, lamp, 4, FRAME * frame, 200).brightness).collect()
        };
        let (first, second) = (levels(0), levels(1));
        assert_ne!(first, second);
        for levels in [first, second] {
            let (min, max) = (levels.iter().min().unwrap(), levels.iter().max().unwrap());
            assert!((80..110).contains(min), "darkest {min}");
            assert!((170..=200).contains(max), "brightest {max}");
        }
    }

    /// Also covers the way from the last color back to the first.
    #[test]
    fn no_shipped_ambience_jumps() {
        for ambience in shipped() {
            let frames = (ambience.cycle_secs * 1.1 / FRAME.as_secs_f32()) as u32;
            let at = |frame| {
                let light = light_at(&ambience, 2, 4, FRAME * frame, 255);
                let (r, g, b, w) = light.color;
                [r, g, b, w, light.brightness]
            };
            for frame in 0..frames.max(4000) {
                let step = at(frame).iter().zip(at(frame + 1)).map(|(a, b)| a.abs_diff(b)).max().unwrap();
                assert!(step <= 12, "{} jumps by {step} in frame {frame}", ambience.name);
            }
        }
    }

    #[test]
    fn a_single_color_and_no_brightness_work() {
        for effect in [Effect::Flow, Effect::Flicker] {
            let ambience = Ambience { effect, colors: vec![[1, 2, 3, 4]], ..flow(1.0) };
            let light = light_at(&ambience, 5, 0, Duration::from_secs(7), 0);
            assert_eq!(light, StaticLight { color: (1, 2, 3, 4), brightness: 0 });
        }
    }

    fn shipped() -> Vec<Ambience> {
        load_ambiences(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../config/ambiences.toml")).unwrap()
    }
}
