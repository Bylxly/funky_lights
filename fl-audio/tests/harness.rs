//! Offline test harness for the audio analysis pipeline.
//!
//! Generates synthetic music scenarios with known kick ground truth, runs the
//! full pipeline over them, logs every stage to CSV (target/harness/*.csv) and
//! computes objective metrics:
//!
//! - detection rate: fraction of real kicks producing a final peak >= 0.5
//! - false positives per minute: peaks where no kick is
//! - contrast: mean kick peak brightness vs. brightness between kicks
//! - timing error: distance between detected peak and true kick onset
//! - flash width: how many frames a kick flash stays visibly bright
//!
//! Run with: cargo test -p fl-audio --test harness -- --nocapture

use std::fs;
use std::path::PathBuf;

use fl_audio::Pipeline;
use fl_config::{AudioConfig, BandConfig};

const SAMPLE_RATE: u32 = 44100;
const BUFFER_SIZE: u32 = 1024;
const FRAME_MS: f32 = BUFFER_SIZE as f32 / SAMPLE_RATE as f32 * 1000.0; // ~23.2 ms

/// Final output level that counts as "the lamp flashed".
const DETECT_LEVEL: f32 = 0.5;
/// Final output level that is clearly visible as glow on a lamp.
const VISIBLE_LEVEL: f32 = 0.25;
/// Max distance (frames) between true kick onset and detection to count as hit.
const MATCH_TOLERANCE_FRAMES: usize = 3;

// --------------------------------------------------------------------------
// Deterministic RNG (xorshift64*), so runs are reproducible.
// --------------------------------------------------------------------------

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    /// Uniform in [-1, 1).
    fn noise(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let bits = (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as u32;
        (bits as f32 / (1u32 << 24) as f32) * 2.0 - 1.0
    }
}

// --------------------------------------------------------------------------
// Signal synthesis
// --------------------------------------------------------------------------

/// Classic techno kick: pitch sweep 150 -> 48 Hz, exponential amplitude decay,
/// plus a short broadband click for the beater transient.
fn add_kick(buf: &mut [f32], onset: usize, gain: f32, rng: &mut Rng) {
    let sr = SAMPLE_RATE as f32;
    let dur = (0.20 * sr) as usize;
    let (f_start, f_end) = (150.0f32, 48.0f32);
    let tau_freq = 0.030f32;
    let tau_amp = 0.100f32;

    let mut phase = 0.0f64;
    for i in 0..dur {
        let idx = onset + i;
        if idx >= buf.len() {
            break;
        }
        let t = i as f32 / sr;
        let f = f_end + (f_start - f_end) * (-t / tau_freq).exp();
        phase += 2.0 * std::f64::consts::PI * f as f64 / sr as f64;
        let amp = (-t / tau_amp).exp();
        buf[idx] += gain * amp * phase.sin() as f32;
    }
    // 3 ms click
    let click = (0.003 * sr) as usize;
    for i in 0..click {
        let idx = onset + i;
        if idx >= buf.len() {
            break;
        }
        let t = i as f32 / sr;
        buf[idx] += gain * 0.4 * (-t / 0.001).exp() * rng.noise();
    }
}

/// Closed hi-hat: short noise burst, high-passed twice (first differences)
/// so almost no energy leaks into the low bands.
fn add_hihat(buf: &mut [f32], onset: usize, gain: f32, rng: &mut Rng) {
    let sr = SAMPLE_RATE as f32;
    let dur = (0.050 * sr) as usize;
    let (mut prev1, mut prev2) = (0.0f32, 0.0f32);
    for i in 0..dur {
        let idx = onset + i;
        if idx >= buf.len() {
            break;
        }
        let w = rng.noise();
        let hp1 = w - prev1;
        prev1 = w;
        let hp2 = hp1 - prev2;
        prev2 = hp1;
        let t = i as f32 / sr;
        buf[idx] += gain * 0.5 * (-t / 0.012).exp() * hp2;
    }
}

/// Clap on beats 2/4: noise burst, one high-pass stage (mid-heavy, no sub).
fn add_clap(buf: &mut [f32], onset: usize, gain: f32, rng: &mut Rng) {
    let sr = SAMPLE_RATE as f32;
    let dur = (0.120 * sr) as usize;
    let mut prev = 0.0f32;
    for i in 0..dur {
        let idx = onset + i;
        if idx >= buf.len() {
            break;
        }
        let w = rng.noise();
        let hp = w - prev;
        prev = w;
        let t = i as f32 / sr;
        buf[idx] += gain * 0.7 * (-t / 0.030).exp() * hp;
    }
}

/// Offbeat bass stab at 90 Hz: 10 ms attack, short sustain, exponential release.
/// This is the classic false-positive trap for kick detectors.
fn add_bass_stab(buf: &mut [f32], onset: usize, gain: f32) {
    let sr = SAMPLE_RATE as f32;
    let attack = (0.010 * sr) as usize;
    let sustain = (0.150 * sr) as usize;
    let release = (0.060 * sr) as usize;
    let dur = attack + sustain + release;
    let freq = 90.0f32;

    let mut phase = 0.0f64;
    for i in 0..dur {
        let idx = onset + i;
        if idx >= buf.len() {
            break;
        }
        phase += 2.0 * std::f64::consts::PI * freq as f64 / sr as f64;
        let env = if i < attack {
            i as f32 / attack as f32
        } else if i < attack + sustain {
            1.0
        } else {
            let t = (i - attack - sustain) as f32 / sr;
            (-t / 0.020).exp()
        };
        buf[idx] += gain * env * phase.sin() as f32;
    }
}

/// Sustained pad chord in the mids.
fn add_pad(buf: &mut [f32], gain: f32) {
    let sr = SAMPLE_RATE as f32;
    for (idx, sample) in buf.iter_mut().enumerate() {
        let t = idx as f32 / sr;
        let v = (2.0 * std::f32::consts::PI * 440.0 * t).sin()
            + (2.0 * std::f32::consts::PI * 660.0 * t).sin();
        *sample += gain * 0.5 * v;
    }
}

// --------------------------------------------------------------------------
// Scenarios
// --------------------------------------------------------------------------

struct Scenario {
    name: String,
    samples: Vec<f32>,
    /// Sample indices of true kick onsets.
    kick_onsets: Vec<usize>,
}

#[derive(Clone, Copy)]
struct Layers {
    kicks: bool,
    hats: bool,
    bass_stabs: bool,
    claps: bool,
    pad: bool,
    noise_floor: f32,
}

const BUSY: Layers = Layers {
    kicks: true,
    hats: true,
    bass_stabs: true,
    claps: true,
    pad: true,
    noise_floor: 0.01,
};

fn build_scenario(
    name: &str,
    bpm: f32,
    duration_s: f32,
    layers: Layers,
    gain_env: impl Fn(usize) -> f32,
) -> Scenario {
    build_scenario_ext(name, bpm, duration_s, layers, gain_env, |_| Some(1.0))
}

/// `kick_gain(beat_no)` returns the gain of the kick on that beat,
/// or None to skip it (breakdowns).
fn build_scenario_ext(
    name: &str,
    bpm: f32,
    duration_s: f32,
    layers: Layers,
    gain_env: impl Fn(usize) -> f32,
    kick_gain: impl Fn(usize) -> Option<f32>,
) -> Scenario {
    let total = (duration_s * SAMPLE_RATE as f32) as usize;
    let mut buf = vec![0.0f32; total];
    let mut rng = Rng::new(0xF00D_CAFE);

    let beat = (60.0 / bpm * SAMPLE_RATE as f32) as usize;
    let eighth = beat / 2;
    let mut kick_onsets = Vec::new();

    // start half a beat in so the pipeline has warm-up time
    let mut beat_no = 0usize;
    let mut pos = eighth;
    while pos + beat < total {
        if layers.kicks {
            if let Some(gain) = kick_gain(beat_no) {
                add_kick(&mut buf, pos, gain, &mut rng);
                kick_onsets.push(pos);
            }
        }
        if layers.bass_stabs {
            add_bass_stab(&mut buf, pos + eighth, 0.5);
        }
        if layers.hats {
            add_hihat(&mut buf, pos, 0.3, &mut rng);
            add_hihat(&mut buf, pos + eighth, 0.35, &mut rng);
        }
        if layers.claps && beat_no % 2 == 1 {
            add_clap(&mut buf, pos, 0.35, &mut rng);
        }
        beat_no += 1;
        pos += beat;
    }

    if layers.pad {
        add_pad(&mut buf, 0.10);
    }
    if layers.noise_floor > 0.0 {
        for sample in buf.iter_mut() {
            *sample += layers.noise_floor * rng.noise();
        }
    }

    // master gain envelope + clamp like a limiter would
    for (idx, sample) in buf.iter_mut().enumerate() {
        *sample = (*sample * 0.8 * gain_env(idx)).clamp(-1.0, 1.0);
    }

    Scenario {
        name: name.to_string(),
        samples: buf,
        kick_onsets,
    }
}

fn standard_scenarios() -> Vec<Scenario> {
    let dur = 24.0;
    vec![
        build_scenario(
            "clean_145",
            145.0,
            dur,
            Layers { hats: false, bass_stabs: false, claps: false, pad: false, ..BUSY },
            |_| 1.0,
        ),
        build_scenario("busy_145", 145.0, dur, BUSY, |_| 1.0),
        build_scenario("busy_128", 128.0, dur, BUSY, |_| 1.0),
        build_scenario("quiet_busy_145", 145.0, dur, BUSY, |_| 0.25),
        build_scenario("ramp_busy_145", 145.0, dur, BUSY, move |i| {
            // fade from full level down to 20% over the scenario
            1.0 - 0.8 * (i as f32 / (dur * SAMPLE_RATE as f32))
        }),
        build_scenario(
            "nokick_busy",
            145.0,
            dur,
            Layers { kicks: false, ..BUSY },
            |_| 1.0,
        ),
        build_scenario("busy_160", 160.0, dur, BUSY, |_| 1.0),
        // kick velocity varies like a human-programmed groove
        build_scenario_ext("velocity_145", 145.0, dur, BUSY, |_| 1.0, |beat| {
            Some(match beat % 4 {
                0 => 1.0,
                1 => 0.8,
                2 => 0.9,
                3 => 0.7,
                _ => unreachable!(),
            })
        }),
        // breakdown: kick pauses for 8 s while the bassline keeps running,
        // then comes back - detection must recover instantly
        build_scenario_ext("breakdown_145", 145.0, dur, BUSY, |_| 1.0, |beat| {
            let bps = 145.0 / 60.0;
            let t = beat as f32 / bps;
            if (8.0..16.0).contains(&t) { None } else { Some(1.0) }
        }),
        // sudden level drop (DJ transition): -12 dB from 12 s on -
        // detection must recover within a couple of kicks
        build_scenario("drop12db_145", 145.0, dur, BUSY, move |i| {
            if (i as f32) < 12.0 * SAMPLE_RATE as f32 { 1.0 } else { 0.25 }
        }),
    ]
}

// --------------------------------------------------------------------------
// Pipeline runner + CSV logging
// --------------------------------------------------------------------------

struct FrameRow {
    time_s: f32,
    is_kick: bool,
    raw_flux: f32,
    threshold: f32,
    gated: f32,
    normalized: f32,
    final_out: f32,
}

fn run_pipeline(config: &AudioConfig, scenario: &Scenario) -> Vec<FrameRow> {
    let mut pipeline = Pipeline::new(config.clone());
    let n = BUFFER_SIZE as usize;
    let frame_count = scenario.samples.len() / n;

    let kick_frames: Vec<usize> = scenario.kick_onsets.iter().map(|&s| s / n).collect();

    let mut rows = Vec::with_capacity(frame_count);
    for f in 0..frame_count {
        let out = pipeline.process_frame(&scenario.samples[f * n..(f + 1) * n]);
        rows.push(FrameRow {
            time_s: f as f32 * FRAME_MS / 1000.0,
            is_kick: kick_frames.contains(&f),
            raw_flux: out.raw_flux,
            threshold: out.threshold,
            gated: out.gated_flux,
            normalized: out.normalized_flux,
            final_out: out.sub_bass,
        });
    }
    rows
}

fn harness_dir() -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/harness");
    fs::create_dir_all(&dir).expect("create harness dir");
    dir
}

fn write_csv(rows: &[FrameRow], name: &str) {
    let mut csv = String::from("frame,time_s,kick,raw_flux,threshold,gated,normalized,final\n");
    for (f, r) in rows.iter().enumerate() {
        csv.push_str(&format!(
            "{},{:.4},{},{},{},{},{},{}\n",
            f, r.time_s, r.is_kick as u8, r.raw_flux, r.threshold, r.gated, r.normalized, r.final_out
        ));
    }
    fs::write(harness_dir().join(format!("{name}.csv")), csv).expect("write csv");
}

// --------------------------------------------------------------------------
// Metrics
// --------------------------------------------------------------------------

#[derive(Debug)]
struct Metrics {
    kicks: usize,
    hits: usize,
    false_positives: usize,
    detection_rate: f32,
    fp_per_min: f32,
    /// mean kick peak / mean brightness far away from kicks
    contrast: f32,
    /// mean final output outside kick windows ("dark between kicks" -> ~0)
    off_mean: f32,
    off_p95: f32,
    timing_mean_ms: f32,
    /// mean frames per hit with final >= VISIBLE_LEVEL
    flash_frames: f32,
}

fn compute_metrics(rows: &[FrameRow]) -> Metrics {
    let final_out: Vec<f32> = rows.iter().map(|r| r.final_out).collect();
    let kick_frames: Vec<usize> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.is_kick)
        .map(|(f, _)| f)
        .collect();

    // detections = rising edges above DETECT_LEVEL
    let mut detections = Vec::new();
    for f in 1..final_out.len() {
        if final_out[f] >= DETECT_LEVEL && final_out[f - 1] < DETECT_LEVEL {
            detections.push(f);
        }
    }

    // greedy matching: each detection to the nearest unmatched kick within tolerance
    let mut kick_matched = vec![false; kick_frames.len()];
    let mut det_matched = vec![false; detections.len()];
    let mut timing_sum_ms = 0.0f32;
    for (di, &d) in detections.iter().enumerate() {
        let mut best: Option<(usize, usize)> = None; // (kick idx, distance)
        for (ki, &k) in kick_frames.iter().enumerate() {
            if kick_matched[ki] {
                continue;
            }
            let dist = d.abs_diff(k);
            if dist <= MATCH_TOLERANCE_FRAMES && best.map_or(true, |(_, bd)| dist < bd) {
                best = Some((ki, dist));
            }
        }
        if let Some((ki, dist)) = best {
            kick_matched[ki] = true;
            det_matched[di] = true;
            timing_sum_ms += dist as f32 * FRAME_MS;
        }
    }

    let hits = kick_matched.iter().filter(|&&m| m).count();
    let false_positives = det_matched.iter().filter(|&&m| !m).count();

    // contrast: peak in [k, k+3] vs mean outside [k-2, k+6]
    let mut peak_sum = 0.0f32;
    for &k in &kick_frames {
        let end = (k + 4).min(final_out.len());
        let peak = final_out[k..end].iter().cloned().fold(0.0f32, f32::max);
        peak_sum += peak;
    }
    let mean_peak = if kick_frames.is_empty() { 0.0 } else { peak_sum / kick_frames.len() as f32 };

    let mut off_values: Vec<f32> = rows
        .iter()
        .enumerate()
        .filter(|(f, _)| {
            !kick_frames
                .iter()
                .any(|&k| (*f as i64) >= k as i64 - 2 && (*f as i64) <= k as i64 + 6)
        })
        .map(|(_, r)| r.final_out)
        .collect();
    off_values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let off_mean = if off_values.is_empty() {
        0.0
    } else {
        off_values.iter().sum::<f32>() / off_values.len() as f32
    };
    let off_p95 = if off_values.is_empty() {
        0.0
    } else {
        off_values[((off_values.len() as f32 * 0.95) as usize).min(off_values.len() - 1)]
    };

    // flash width: frames >= VISIBLE_LEVEL after each matched kick peak
    let mut flash_sum = 0usize;
    let mut flash_count = 0usize;
    for (ki, &k) in kick_frames.iter().enumerate() {
        if !kick_matched[ki] {
            continue;
        }
        let mut width = 0;
        let mut f = k;
        // find first visible frame in window, then run length
        while f < final_out.len() && f <= k + MATCH_TOLERANCE_FRAMES && final_out[f] < VISIBLE_LEVEL {
            f += 1;
        }
        while f < final_out.len() && final_out[f] >= VISIBLE_LEVEL {
            width += 1;
            f += 1;
        }
        flash_sum += width;
        flash_count += 1;
    }

    let duration_min = rows.len() as f32 * FRAME_MS / 1000.0 / 60.0;

    Metrics {
        kicks: kick_frames.len(),
        hits,
        false_positives,
        detection_rate: if kick_frames.is_empty() { f32::NAN } else { hits as f32 / kick_frames.len() as f32 },
        fp_per_min: false_positives as f32 / duration_min,
        contrast: mean_peak / off_mean.max(1e-4),
        off_mean,
        off_p95,
        timing_mean_ms: if hits > 0 { timing_sum_ms / hits as f32 } else { f32::NAN },
        flash_frames: if flash_count > 0 { flash_sum as f32 / flash_count as f32 } else { f32::NAN },
    }
}

// --------------------------------------------------------------------------
// Config under test
// --------------------------------------------------------------------------

#[derive(Clone)]
struct Params {
    sub_min: f32,
    sub_max: f32,
    /// envelope release factor for the kick flash (smoothing_sub_bass)
    release: f32,
    sensitivity: f32,
    window_frames: u32,
    peak_decay: f32,
    /// threshold floor as fraction of the recent flux maximum
    floor: f32,
    refractory: u32,
    fft_frames: u32,
}

// Tuned values; must match config/audio.toml.
impl Default for Params {
    fn default() -> Self {
        Self {
            sub_min: 40.0,
            sub_max: 80.0,
            release: 0.5,
            sensitivity: 2.0,
            window_frames: 43,
            peak_decay: 0.995,
            floor: 0.35,
            refractory: 6,
            fft_frames: 2,
        }
    }
}

fn make_config(p: &Params) -> AudioConfig {
    AudioConfig::new(
        SAMPLE_RATE,
        BUFFER_SIZE,
        p.release,
        0.2,  // smoothing_bass
        0.75, // smoothing_mid
        0.75, // smoothing_high
        16.0, // drop_breakdown_secs
        2.5,  // drop_kick_ratio
        0.5,  // drop_bass_fullness
        260,  // strobe_duration_frames
        p.sensitivity,
        p.window_frames,
        p.peak_decay,
        p.floor,
        p.refractory,
        p.fft_frames,
        "default".to_string(),
        BandConfig::new(p.sub_min, p.sub_max),
        BandConfig::new(60.0, 250.0),
        BandConfig::new(250.0, 4000.0),
        BandConfig::new(4000.0, 20000.0),
    )
}

fn print_report(label: &str, config: &AudioConfig) {
    println!("\n=== {label} ===");
    println!(
        "{:<16} {:>5} {:>5} {:>4} {:>8} {:>8} {:>9} {:>9} {:>9} {:>9} {:>7}",
        "scenario", "kicks", "hits", "FP", "det_rate", "FP/min", "contrast", "off_mean", "off_p95", "timing", "flash"
    );
    for scenario in standard_scenarios() {
        let rows = run_pipeline(config, &scenario);
        write_csv(&rows, &scenario.name);
        let m = compute_metrics(&rows);
        println!(
            "{:<16} {:>5} {:>5} {:>4} {:>8.2} {:>8.1} {:>9.1} {:>9.4} {:>9.4} {:>7.1}ms {:>7.1}",
            scenario.name,
            m.kicks,
            m.hits,
            m.false_positives,
            m.detection_rate,
            m.fp_per_min,
            m.contrast,
            m.off_mean,
            m.off_p95,
            m.timing_mean_ms,
            m.flash_frames
        );
    }
}

/// Composite quality score across all scenarios (higher = better).
/// Missing a kick is the worst failure, glow between kicks and false
/// positives next, timing last.
fn score_params(params: &Params, scenarios: &[Scenario]) -> f32 {
    let config = make_config(params);
    let mut score = 0.0f32;
    for scenario in scenarios {
        let rows = run_pipeline(&config, scenario);
        let m = compute_metrics(&rows);
        if m.kicks > 0 {
            score += m.detection_rate * 10.0;
            score -= (m.timing_mean_ms.max(0.0) / 100.0).min(1.0);
            // flash should be visible for 2-5 frames
            if m.flash_frames < 2.0 || m.flash_frames > 6.0 {
                score -= 1.0;
            }
        }
        score -= (m.fp_per_min / 60.0).min(3.0);
        score -= m.off_p95 * 2.0;
        score -= m.off_mean * 4.0;
    }
    score
}

#[test]
fn metrics_report() {
    let params = Params::default();
    print_report("tuned parameters (audio.toml)", &make_config(&params));
    println!("score: {:.2}", score_params(&params, &standard_scenarios()));
}

/// Locks in the tuned quality so regressions in the pipeline fail loudly.
/// nokick_busy and the breakdown pause are excluded from the FP gate:
/// without an absolute level reference, the strongest sub-bass rhythm
/// (the offbeat bassline) intentionally takes over in kickless passages.
#[test]
fn quality_gates() {
    let config = make_config(&Params::default());
    for scenario in standard_scenarios() {
        let rows = run_pipeline(&config, &scenario);
        let m = compute_metrics(&rows);
        if m.kicks == 0 {
            continue;
        }
        // After a sudden -12 dB level jump the threshold floor needs ~1.6 s
        // (flux_peak_decay) to adapt, missing ~4 kicks - accepted trade-off
        // against basslines taking over too quickly in breakdowns.
        let det_gate = if scenario.name == "drop12db_145" { 0.85 } else { 0.98 };
        assert!(
            m.detection_rate >= det_gate,
            "{}: detection rate {:.2} below gate {det_gate}",
            scenario.name,
            m.detection_rate
        );
        if scenario.name != "breakdown_145" {
            assert!(
                m.fp_per_min <= 5.0,
                "{}: {:.1} false positives/min above gate",
                scenario.name,
                m.fp_per_min
            );
            assert!(
                m.off_p95 <= 0.1,
                "{}: off_p95 {:.3} above gate (glow between kicks)",
                scenario.name,
                m.off_p95
            );
            assert!(
                m.contrast >= 20.0,
                "{}: contrast {:.1} below gate",
                scenario.name,
                m.contrast
            );
        }
        assert!(
            m.timing_mean_ms <= 60.0,
            "{}: timing {:.1} ms above gate",
            scenario.name,
            m.timing_mean_ms
        );
        assert!(
            (1.5..=6.0).contains(&m.flash_frames),
            "{}: flash width {:.1} frames outside 1.5-6",
            scenario.name,
            m.flash_frames
        );
    }
}

/// Claps (mid) and offbeat hi-hats (high) must produce a visible flash.
#[test]
fn mid_and_high_flash_on_hits() {
    let scenario = build_scenario("busy_145", 145.0, 24.0, BUSY, |_| 1.0);
    let mut pipeline = Pipeline::new(make_config(&Params::default()));
    let frames: Vec<_> = scenario
        .samples
        .chunks_exact(BUFFER_SIZE as usize)
        .map(|samples| pipeline.process_frame(samples))
        .collect();
    // mean brightness jump within 5 frames after each hit
    let mean_rise = |hits: &[usize], band: fn(&fl_audio::FrameOutput) -> f32| {
        let rises = hits.iter().map(|&hit| {
            let f = hit / BUFFER_SIZE as usize;
            let before = band(&frames[f - 1]).min(band(&frames[f]));
            frames[f..f + 5].iter().map(band).fold(0.0f32, f32::max) - before
        });
        rises.sum::<f32>() / hits.len() as f32
    };

    let eighth = (60.0 / 145.0 * SAMPLE_RATE as f32) as usize / 2;
    // skip the first beats (warm-up) and the last one (end of the buffer)
    let beats = &scenario.kick_onsets[3..scenario.kick_onsets.len() - 1];
    let claps: Vec<usize> = beats.iter().copied().step_by(2).collect();
    let hats: Vec<usize> = beats.iter().map(|onset| onset + eighth).collect();

    let mid = mean_rise(&claps, |frame| frame.mid);
    let high = mean_rise(&hats, |frame| frame.high);
    assert!(mid >= 0.4, "clap flash in mid only {mid:.2}");
    assert!(high >= 0.4, "hi-hat flash in high only {high:.2}");
}

/// Faint input noise after the music (-70 dBFS) must not light up the lamps
/// once the tracked maxima have decayed.
#[test]
fn noise_after_music_stays_dark() {
    let mut samples = build_scenario("busy_145", 145.0, 10.0, BUSY, |_| 1.0).samples;
    let mut rng = Rng::new(42);
    // uniform noise: rms = peak / sqrt(3)
    let peak = 10.0f32.powf(-70.0 / 20.0) * 3.0f32.sqrt();
    samples.extend((0..60 * SAMPLE_RATE).map(|_| peak * rng.noise()));

    let mut pipeline = Pipeline::new(make_config(&Params::default()));
    let frames: Vec<_> = samples
        .chunks_exact(BUFFER_SIZE as usize)
        .map(|samples| pipeline.process_frame(samples))
        .collect();
    // from 2 s after the music on
    let quiet = &frames[(12.0 * 1000.0 / FRAME_MS) as usize..];
    let peak_of = |band: fn(&fl_audio::FrameOutput) -> f32| quiet.iter().map(band).fold(0.0f32, f32::max);
    let (bass, mid, high) = (peak_of(|f| f.bass), peak_of(|f| f.mid), peak_of(|f| f.high));
    assert!(
        bass < 0.02 && mid < 0.02 && high < 0.02,
        "noise lights up: bass {bass:.2}, mid {mid:.2}, high {high:.2}"
    );
}

/// Times (s) at which the pipeline reports a drop.
fn drop_times(samples: &[f32]) -> Vec<f32> {
    let mut pipeline = Pipeline::new(make_config(&Params::default()));
    samples
        .chunks_exact(BUFFER_SIZE as usize)
        .enumerate()
        .filter_map(|(f, samples)| pipeline.process_frame(samples).is_drop.then_some(f as f32 * FRAME_MS / 1000.0))
        .collect()
}

/// Full beat with a breakdown (only hats, claps and pad) between `from` and `to` seconds.
/// `rolling_bass` adds a bass that keeps going between the kicks, like in techno.
fn song_with_breakdown(from: f32, to: f32, rolling_bass: bool) -> Vec<f32> {
    let sr = SAMPLE_RATE as f32;
    let mut samples = build_scenario("busy_128", 128.0, 40.0, BUSY, |_| 1.0).samples;
    if rolling_bass {
        for (i, sample) in samples.iter_mut().enumerate() {
            *sample += 0.4 * (2.0 * std::f32::consts::PI * 100.0 * i as f32 / sr).sin();
        }
    }
    let breakdown_layers = Layers { kicks: false, bass_stabs: false, ..BUSY };
    let breakdown = build_scenario("breakdown", 128.0, 40.0, breakdown_layers, |_| 1.0).samples;
    let range = (from * sr) as usize..(to * sr) as usize;
    samples[range.clone()].copy_from_slice(&breakdown[range]);
    samples
}

/// The drop is the beat coming back (on its second kick), not the moment the energy falls.
#[test]
fn drop_fires_when_the_beat_returns() {
    let drops = drop_times(&song_with_breakdown(12.0, 30.0, true));
    assert_eq!(drops.len(), 1, "{drops:?}");
    assert!((30.0..31.2).contains(&drops[0]), "{drops:?}");
}

/// Same song, but without bass between the kicks: too light for a strobe.
#[test]
fn light_songs_get_no_drop() {
    let drops = drop_times(&song_with_breakdown(12.0, 30.0, false));
    assert!(drops.is_empty(), "{drops:?}");
}

#[test]
fn steady_beats_and_short_breaks_are_no_drops() {
    for scenario in standard_scenarios() {
        let drops = drop_times(&scenario.samples);
        assert!(drops.is_empty(), "{}: {drops:?}", scenario.name);
    }
    for length in [1.0, 4.0, 12.0] {
        let drops = drop_times(&song_with_breakdown(12.0, 12.0 + length, true));
        assert!(drops.is_empty(), "{length} s break: {drops:?}");
    }
}

#[test]
fn next_song_after_silence_is_no_drop() {
    let mut song = song_with_breakdown(0.0, 0.0, true);
    song.truncate(12 * SAMPLE_RATE as usize);
    let mut samples = song.clone();
    samples.extend(vec![0.0; 20 * SAMPLE_RATE as usize]);
    samples.extend(song);
    let drops = drop_times(&samples);
    assert!(drops.is_empty(), "{drops:?}");
}

#[test]
#[ignore] // slow; run with: cargo test -p fl-audio --test harness -- --ignored --nocapture
fn param_sweep() {
    let scenarios = standard_scenarios();
    let mut results: Vec<(f32, String)> = Vec::new();

    for &peak_decay in &[0.99f32, 0.995, 0.998] {
        for &floor in &[0.3f32, 0.35, 0.4] {
            for &release in &[0.5f32, 0.6] {
                for &refractory in &[4u32, 6] {
                    let p = Params {
                        fft_frames: 2,
                        floor,
                        release,
                        sub_max: 80.0,
                        refractory,
                        peak_decay,
                        ..Params::default()
                    };
                    let s = score_params(&p, &scenarios);
                    results.push((
                        s,
                        format!(
                            "decay={:.3} floor={:.2} release={:.1} refr={}",
                            peak_decay, floor, release, refractory
                        ),
                    ));
                }
            }
        }
    }

    results.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    println!("\n=== top 20 of {} configs ===", results.len());
    for (s, label) in results.iter().take(20) {
        println!("{s:8.2}  {label}");
    }
    println!("=== bottom 3 ===");
    for (s, label) in results.iter().rev().take(3) {
        println!("{s:8.2}  {label}");
    }
}
