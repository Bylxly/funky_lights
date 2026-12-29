//! What the lamps show right now, and the commands that change it while the engine runs.

use crate::ambience;
use crate::scene::{FixtureAssignment, Scene};
use fl_config::ambience::Ambience;
use std::collections::HashMap;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// A fixed light that ignores the music.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaticLight {
    /// Red, green, blue, white.
    pub color: (u8, u8, u8, u8),
    pub brightness: u8,
}

/// What a lamp follows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LampLight {
    /// The music scene.
    Music,
    Static(StaticLight),
    /// The ambience, at most this bright.
    Ambience { brightness: u8 },
}

pub(crate) enum Command {
    SetScene(Scene),
    SetAmbience(Ambience),
    SetLamp { lamp: usize, light: LampLight },
}

/// Controls a running engine. The render loop picks changes up with its next frame.
#[derive(Clone)]
pub struct EngineHandle {
    commands: Sender<Command>,
}

impl EngineHandle {
    pub(crate) fn new(commands: Sender<Command>) -> Self {
        Self { commands }
    }

    /// Replaces the music scene and restarts its rotation. Lamps that do not follow the music stay as they are.
    pub fn set_scene(&self, scene: Scene) {
        self.send(Command::SetScene(scene));
    }

    /// Replaces the ambience and starts it from the beginning.
    pub fn set_ambience(&self, ambience: Ambience) {
        self.send(Command::SetAmbience(ambience));
    }

    /// `lamp` is its position in the scene, starting at 0.
    pub fn set_lamp(&self, lamp: usize, light: LampLight) {
        self.send(Command::SetLamp { lamp, light });
    }

    fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            eprintln!("Engine: render loop has stopped, command ignored");
        }
    }
}

pub(crate) struct Show {
    scene: Scene,
    /// The lamps that do not follow the music.
    own_lights: HashMap<usize, LampLight>,
    /// Lamps on ambience stay dark until there is one.
    ambience: Option<Ambience>,
    ambience_start: Instant,
    rotation_offset: usize,
    last_rotation: Instant,
}

impl Show {
    pub(crate) fn new() -> Self {
        Self {
            scene: Scene::default(),
            own_lights: HashMap::new(),
            ambience: None,
            ambience_start: Instant::now(),
            rotation_offset: 0,
            last_rotation: Instant::now(),
        }
    }

    pub(crate) fn apply(&mut self, command: Command, now: Instant) {
        match command {
            Command::SetScene(scene) => {
                self.scene = scene;
                self.restart_rotation(now);
            }
            Command::SetAmbience(ambience) => {
                self.ambience = Some(ambience);
                self.ambience_start = now;
            }
            Command::SetLamp { lamp, light: LampLight::Music } => {
                let music_was_off = self.music_lamps().next().is_none();
                self.own_lights.remove(&lamp);
                if music_was_off {
                    self.restart_rotation(now);
                }
            }
            Command::SetLamp { lamp, light } => {
                self.own_lights.insert(lamp, light);
            }
        }
    }

    /// Moves the roles on by one lamp whenever the scene's period has passed.
    pub(crate) fn rotate(&mut self, now: Instant) {
        let period_secs = self.scene.get_rotation_period_secs();
        if period_secs > 0.0
            && now.duration_since(self.last_rotation) >= Duration::from_secs_f32(period_secs)
        {
            self.rotation_offset += 1;
            self.last_rotation = now;
        }
    }

    fn restart_rotation(&mut self, now: Instant) {
        self.rotation_offset = 0;
        self.last_rotation = now;
    }

    pub(crate) fn lamps(&self) -> &[FixtureAssignment] {
        self.scene.get_assignments()
    }

    /// Whether the scene flashes after a drop at all.
    pub(crate) fn has_drop_strobe(&self) -> bool {
        self.scene.get_drop_strobe()
    }

    /// The lamps that currently follow the music.
    fn music_lamps(&self) -> impl Iterator<Item = &FixtureAssignment> {
        self.lamps()
            .iter()
            .enumerate()
            .filter(|(lamp, _)| !self.own_lights.contains_key(lamp))
            .map(|(_, assignment)| assignment)
    }

    /// What the lamp shows at `now` if it does not follow the music.
    pub(crate) fn own_light(&self, lamp: usize, now: Instant) -> Option<StaticLight> {
        match *self.own_lights.get(&lamp)? {
            LampLight::Music => None,
            LampLight::Static(light) => Some(light),
            LampLight::Ambience { brightness } => Some(match &self.ambience {
                Some(ambience) => {
                    let running = now.duration_since(self.ambience_start);
                    ambience::light_at(ambience, lamp, self.lamps().len(), running, brightness)
                }
                None => StaticLight { color: (0, 0, 0, 0), brightness: 0 },
            }),
        }
    }

    /// The assignment whose color and response the lamp plays at the moment.
    /// The role of a lamp that does not follow the music is skipped until the rotation moves it on.
    pub(crate) fn role(&self, lamp: usize) -> &FixtureAssignment {
        let lamps = self.lamps();
        &lamps[(lamp + self.rotation_offset) % lamps.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::FrequencyResponse;
    use fl_config::ambience::Effect;
    use fl_config::loader::load_fixture_config;
    use fl_config::look::{MusicLook, Role};
    use std::path::Path;
    use std::sync::Arc;

    const RED: StaticLight = StaticLight { color: (255, 0, 0, 0), brightness: 128 };

    /// Four lamps whose roles are told apart by their red value 0 to 3.
    fn show(now: Instant) -> Show {
        let mut show = Show::new();
        show.apply(Command::SetScene(scene()), now);
        show
    }

    fn scene() -> Scene {
        let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("../config/fixtures.toml");
        let (_, fixtures) = load_fixture_config(&config).unwrap();
        let assignments = fixtures
            .into_iter()
            .zip(0..)
            .map(|(fixture, red)| {
                let response = FrequencyResponse::new(1.0, 0.0, 0.0, 0.0);
                FixtureAssignment::new(Arc::new(fixture), (red, 0, 0, 0), response, false)
            })
            .collect();
        Scene::new("Test".into(), assignments, 15.0, false)
    }

    fn roles(show: &Show) -> Vec<u8> {
        (0..show.lamps().len()).map(|lamp| show.role(lamp).get_color().0).collect()
    }

    #[test]
    fn a_static_lamp_leaves_the_music_and_comes_back() {
        let now = Instant::now();
        let mut show = show(now);

        show.apply(Command::SetLamp { lamp: 1, light: LampLight::Static(RED) }, now);
        assert_eq!(show.own_light(1, now), Some(RED));
        assert_eq!(show.own_light(0, now), None);
        assert_eq!(show.music_lamps().count(), 3);

        show.apply(Command::SetLamp { lamp: 1, light: LampLight::Music }, now);
        assert_eq!(show.own_light(1, now), None);
        assert_eq!(show.music_lamps().count(), 4);
    }

    #[test]
    fn roles_rotate_once_per_period() {
        let start = Instant::now();
        let mut show = show(start);
        show.rotate(start + Duration::from_secs(14));
        assert_eq!(roles(&show), [0, 1, 2, 3]);
        show.rotate(start + Duration::from_secs(15));
        assert_eq!(roles(&show), [1, 2, 3, 0]);
        show.rotate(start + Duration::from_secs(16));
        assert_eq!(roles(&show), [1, 2, 3, 0]);
    }

    #[test]
    fn a_new_scene_restarts_the_rotation_and_keeps_static_lights() {
        let start = Instant::now();
        let mut show = show(start);
        let later = start + Duration::from_secs(15);
        show.rotate(later);
        show.apply(Command::SetLamp { lamp: 2, light: LampLight::Static(RED) }, later);

        show.apply(Command::SetScene(scene()), later);
        assert_eq!(roles(&show), [0, 1, 2, 3]);
        assert_eq!(show.own_light(2, later), Some(RED));
        show.rotate(later + Duration::from_secs(14));
        assert_eq!(roles(&show), [0, 1, 2, 3]);
    }

    #[test]
    fn rotation_restarts_only_when_the_first_lamp_returns_to_the_music() {
        let start = Instant::now();
        let mut show = show(start);
        let later = start + Duration::from_secs(15);
        show.rotate(later);

        show.apply(Command::SetLamp { lamp: 0, light: LampLight::Static(RED) }, later);
        show.apply(Command::SetLamp { lamp: 0, light: LampLight::Music }, later);
        assert_eq!(roles(&show), [1, 2, 3, 0]);

        for lamp in 0..4 {
            show.apply(Command::SetLamp { lamp, light: LampLight::Static(RED) }, later);
        }
        show.apply(Command::SetLamp { lamp: 3, light: LampLight::Music }, later);
        assert_eq!(roles(&show), [0, 1, 2, 3]);
    }

    #[test]
    fn a_look_repeats_its_roles_when_there_are_more_lamps() {
        let config = Path::new(env!("CARGO_MANIFEST_DIR")).join("../config/fixtures.toml");
        let (_, fixtures) = load_fixture_config(&config).unwrap();
        let fixtures: Vec<_> = fixtures.into_iter().map(Arc::new).collect();
        let role = |red| Role { color: [red, 0, 0, 0], sub_bass: 1.0, bass: 0.0, mid: 0.0, high: 0.0 };
        let look = MusicLook {
            name: "Look".into(),
            rotation_secs: 5.0,
            drop_strobe: true,
            roles: vec![role(1), role(2), role(3)],
        };

        let start = Instant::now();
        let mut show = Show::new();
        show.apply(Command::SetScene(Scene::from_look(&look, &fixtures)), start);
        assert_eq!(roles(&show), [1, 2, 3, 1]);
        assert!(show.has_drop_strobe());
        show.rotate(start + Duration::from_secs(5));
        assert_eq!(roles(&show), [2, 3, 1, 1]);
    }

    #[test]
    fn an_ambience_runs_on_its_lamps_only_and_starts_when_it_is_set() {
        let ambience = |red| Ambience {
            name: "Test".into(),
            effect: Effect::Flow,
            cycle_secs: 10.0,
            spread: 0.0,
            colors: vec![[red, 0, 0, 0], [0, 0, 0, 0]],
        };
        let red_at = |show: &Show, now| show.own_light(1, now).unwrap().color.0;
        let start = Instant::now();
        let mut show = show(start);
        show.apply(Command::SetLamp { lamp: 1, light: LampLight::Ambience { brightness: 90 } }, start);
        assert_eq!(red_at(&show, start), 0);

        show.apply(Command::SetAmbience(ambience(200)), start);
        let later = start + Duration::from_secs(5);
        assert_eq!(show.own_light(1, start).unwrap().brightness, 90);
        assert_eq!((red_at(&show, start), red_at(&show, later)), (200, 0));
        assert_eq!(show.own_light(0, later), None);

        show.apply(Command::SetAmbience(ambience(100)), later);
        assert_eq!(red_at(&show, later), 100);
    }

    #[test]
    fn a_lamp_that_does_not_exist_changes_nothing() {
        let now = Instant::now();
        let mut show = show(now);
        show.apply(Command::SetLamp { lamp: 99, light: LampLight::Static(RED) }, now);
        assert_eq!(show.music_lamps().count(), 4);
    }
}
