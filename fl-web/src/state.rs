//! The state all pages share, and the requests that change it.

use crate::lamp::{Lamp, Mode, Setting};
use crate::scene::{SavedScene, Scene, Snapshot};
use crate::store::Store;
use serde::{Deserialize, Serialize};
use std::fmt::Display;

const MAX_NAME_CHARS: usize = 40;

/// The lamps as the portal controls them.
pub trait Lights: Send + Sync {
    /// Puts a setting on the lamp with that index.
    fn set_lamp(&self, lamp: usize, setting: Setting);
    /// Switches the lamps on music to the look with that index.
    fn set_look(&self, look: usize);
    /// Switches the lamps on ambience to the one with that index.
    fn set_ambience(&self, ambience: usize);
}

/// A music look or an ambience as the page shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Look {
    pub name: String,
    /// Red, green, blue, white of each role or step.
    pub colors: Vec<[u8; 4]>,
}

/// Sent by a page.
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(crate) enum Request {
    SetLamp {
        lamp: usize,
        #[serde(flatten)]
        setting: Setting,
    },
    SetLook { look: usize },
    SetAmbience { ambience: usize },
    LoadScene { id: i64 },
    /// Saves what the lamps do now as a new scene.
    AddScene { name: String },
    /// Saves what the lamps do now in an existing scene.
    OverwriteScene { id: i64 },
    RenameScene { id: i64, name: String },
    DeleteScene { id: i64 },
}

pub(crate) struct State {
    lamps: Vec<Lamp>,
    /// Never empty.
    looks: Vec<Look>,
    look: usize,
    /// Never empty.
    ambiences: Vec<Look>,
    ambience: usize,
    scenes: Vec<SavedScene>,
    active: Option<i64>,
}

/// Sent to the pages.
#[derive(Serialize)]
pub(crate) struct View<'a> {
    lamps: &'a [Lamp],
    looks: &'a [Look],
    look: usize,
    ambiences: &'a [Look],
    ambience: usize,
    scenes: Vec<SceneView<'a>>,
    active: Option<i64>,
    /// The lamps no longer show what the active scene has saved.
    changed: bool,
}

#[derive(Serialize)]
struct SceneView<'a> {
    id: i64,
    name: &'a str,
}

impl State {
    /// Starts with every lamp on music in the first look.
    pub(crate) fn new(
        labels: Vec<String>,
        looks: Vec<Look>,
        ambiences: Vec<Look>,
        scenes: Vec<SavedScene>,
    ) -> Self {
        assert!(!looks.is_empty(), "the portal needs a music look");
        assert!(!ambiences.is_empty(), "the portal needs an ambience");
        let lamps = labels
            .into_iter()
            .map(|label| Lamp { label, setting: Setting::default() })
            .collect();
        Self { lamps, looks, look: 0, ambiences, ambience: 0, scenes, active: None }
    }

    pub(crate) fn restore(&mut self, snapshot: &Snapshot) {
        (self.look, self.ambience) = self.show(&snapshot.scene);
        self.active = snapshot.active.filter(|&id| self.scene(id).is_ok());
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot { scene: self.current(), active: self.active }
    }

    pub(crate) fn send_all(&self, lights: &dyn Lights) {
        lights.set_look(self.look);
        lights.set_ambience(self.ambience);
        for (index, lamp) in self.lamps.iter().enumerate() {
            lights.set_lamp(index, lamp.setting);
        }
    }

    pub(crate) fn view(&self) -> View<'_> {
        View {
            lamps: &self.lamps,
            looks: &self.looks,
            look: self.look,
            ambiences: &self.ambiences,
            ambience: self.ambience,
            scenes: self.scenes.iter().map(|saved| SceneView { id: saved.id, name: &saved.name }).collect(),
            active: self.active,
            changed: self
                .active
                .and_then(|id| self.scene(id).ok())
                .is_some_and(|saved| !self.shows(&saved.scene)),
        }
    }

    /// Carries out a request. On an error, which is worded for the person, nothing has changed.
    pub(crate) fn apply(
        &mut self,
        request: Request,
        lights: &dyn Lights,
        store: Option<&Store>,
    ) -> Result<(), String> {
        let store = || store.ok_or("Szenen lassen sich gerade nicht speichern. Der Grund steht im Terminal.");
        match request {
            Request::SetLamp { lamp: index, setting } => {
                let lamp = self.lamps.get_mut(index).ok_or("Diese Lampe gibt es nicht.")?;
                lamp.setting = setting;
                lights.set_lamp(index, setting);
            }
            Request::SetLook { look } => {
                if look >= self.looks.len() {
                    return Err("Diesen Musik-Look gibt es nicht.".into());
                }
                self.change_look(look, lights);
            }
            Request::SetAmbience { ambience } => {
                if ambience >= self.ambiences.len() {
                    return Err("Dieses Ambiente gibt es nicht.".into());
                }
                self.change_ambience(ambience, lights);
            }
            Request::LoadScene { id } => {
                let scene = self.scene(id)?.scene.clone();
                let (look, ambience) = self.show(&scene);
                self.change_look(look, lights);
                self.change_ambience(ambience, lights);
                for (index, lamp) in self.lamps.iter().enumerate() {
                    lights.set_lamp(index, lamp.setting);
                }
                self.active = Some(id);
            }
            Request::AddScene { name } => {
                let name = self.free_name(&name, None)?;
                let scene = self.current();
                let id = store()?.add(&name, &scene).map_err(not_saved)?;
                self.scenes.push(SavedScene { id, name, scene });
                self.active = Some(id);
            }
            Request::OverwriteScene { id } => {
                let index = self.position(id)?;
                let scene = self.current();
                store()?.overwrite(id, &scene).map_err(not_saved)?;
                self.scenes[index].scene = scene;
                self.active = Some(id);
            }
            Request::RenameScene { id, name } => {
                let index = self.position(id)?;
                let name = self.free_name(&name, Some(id))?;
                store()?.rename(id, &name).map_err(not_saved)?;
                self.scenes[index].name = name;
            }
            Request::DeleteScene { id } => {
                let index = self.position(id)?;
                store()?.delete(id).map_err(not_saved)?;
                self.scenes.remove(index);
                self.active = self.active.filter(|&active| active != id);
            }
        }
        Ok(())
    }

    /// Leaves the engine alone if the look stays, because a new one restarts the rotation.
    fn change_look(&mut self, look: usize, lights: &dyn Lights) {
        if look != self.look {
            self.look = look;
            lights.set_look(look);
        }
    }

    /// Leaves the engine alone if the ambience stays, because a new one starts from the beginning.
    fn change_ambience(&mut self, ambience: usize, lights: &dyn Lights) {
        if ambience != self.ambience {
            self.ambience = ambience;
            lights.set_ambience(ambience);
        }
    }

    fn position(&self, id: i64) -> Result<usize, String> {
        self.scenes
            .iter()
            .position(|saved| saved.id == id)
            .ok_or_else(|| "Diese Szene gibt es nicht mehr.".into())
    }

    fn scene(&self, id: i64) -> Result<&SavedScene, String> {
        self.position(id).map(|index| &self.scenes[index])
    }

    /// The trimmed name, if no scene other than `own` has it.
    fn free_name(&self, name: &str, own: Option<i64>) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Die Szene braucht einen Namen.".into());
        }
        if name.chars().count() > MAX_NAME_CHARS {
            return Err(format!("Der Name darf höchstens {MAX_NAME_CHARS} Zeichen haben."));
        }
        if self.scenes.iter().any(|saved| saved.name == name && Some(saved.id) != own) {
            return Err(format!("Eine Szene namens „{name}“ gibt es schon."));
        }
        Ok(name.into())
    }

    fn current(&self) -> Scene {
        Scene {
            look: self.looks[self.look].name.clone(),
            ambience: self.ambiences[self.ambience].name.clone(),
            lamps: self.lamps.iter().map(|lamp| (lamp.label.clone(), lamp.setting)).collect(),
        }
    }

    /// The look, the ambience and the setting of each lamp that a scene means with today's config.
    fn resolve(&self, scene: &Scene) -> (usize, usize, Vec<Setting>) {
        let look = self.looks.iter().position(|look| look.name == scene.look).unwrap_or(0);
        let ambience = self.ambiences.iter().position(|ambience| ambience.name == scene.ambience).unwrap_or(0);
        let settings = self
            .lamps
            .iter()
            .map(|lamp| scene.lamps.get(&lamp.label).copied().unwrap_or_default())
            .collect();
        (look, ambience, settings)
    }

    /// Takes over the lamps of a scene and returns its look and its ambience.
    fn show(&mut self, scene: &Scene) -> (usize, usize) {
        let (look, ambience, settings) = self.resolve(scene);
        for (lamp, setting) in self.lamps.iter_mut().zip(settings) {
            lamp.setting = setting;
        }
        (look, ambience)
    }

    /// Whether the lamps look like the scene. What no lamp shows does not count: an ambience
    /// that none is on, the color of a lamp that is not static, or the brightness of one on
    /// music or off.
    fn shows(&self, scene: &Scene) -> bool {
        let (look, ambience, settings) = self.resolve(scene);
        look == self.look
            && self.lamps.iter().zip(settings).all(|(lamp, saved)| {
                let now = lamp.setting;
                now.mode == saved.mode
                    && match now.mode {
                        Mode::Music | Mode::Off => true,
                        Mode::Static => now == saved,
                        Mode::Ambience => now.brightness == saved.brightness && ambience == self.ambience,
                    }
            })
    }
}

fn not_saved(err: impl Display) -> String {
    eprintln!("Portal: saving failed: {err}");
    format!("Speichern hat nicht geklappt: {err}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Recorder {
        looks: Mutex<Vec<usize>>,
        ambiences: Mutex<Vec<usize>>,
        lamps: Mutex<Vec<(usize, Setting)>>,
    }

    impl Lights for Recorder {
        fn set_lamp(&self, lamp: usize, setting: Setting) {
            self.lamps.lock().unwrap().push((lamp, setting));
        }
        fn set_look(&self, look: usize) {
            self.looks.lock().unwrap().push(look);
        }
        fn set_ambience(&self, ambience: usize) {
            self.ambiences.lock().unwrap().push(ambience);
        }
    }

    const RED: Setting = Setting { mode: Mode::Static, color: [255, 0, 0], brightness: 100 };
    const OFF: Setting = Setting { mode: Mode::Off, color: [0, 0, 9], brightness: 9 };

    /// A portal with its lamps and its file.
    struct Desk {
        state: State,
        lights: Recorder,
        store: Store,
    }

    impl Desk {
        fn new() -> Self {
            Self { state: state(&["A", "B"], &["One", "Two"], vec![]), lights: Recorder::default(), store: Store::in_memory() }
        }

        fn apply(&mut self, request: Request) -> Result<(), String> {
            self.state.apply(request, &self.lights, Some(&self.store))
        }

        fn set(&mut self, lamp: usize, setting: Setting) {
            self.apply(Request::SetLamp { lamp, setting }).unwrap();
        }

        fn add(&mut self, name: &str) -> i64 {
            self.apply(Request::AddScene { name: name.into() }).unwrap();
            self.state.active.unwrap()
        }

        fn changed(&self) -> bool {
            self.state.view().changed
        }
    }

    fn state(labels: &[&str], looks: &[&str], scenes: Vec<SavedScene>) -> State {
        let named = |names: &[&str]| names.iter().map(|&name| Look { name: name.into(), colors: vec![] }).collect();
        let labels = labels.iter().map(|&label| label.into()).collect();
        State::new(labels, named(looks), named(&["Fire", "Sea"]), scenes)
    }

    fn settings(state: &State) -> Vec<Setting> {
        state.lamps.iter().map(|lamp| lamp.setting).collect()
    }

    #[test]
    fn loading_a_scene_brings_back_lamps_and_look() {
        let mut desk = Desk::new();
        desk.set(0, RED);
        desk.apply(Request::SetLook { look: 1 }).unwrap();
        let id = desk.add("Party");

        desk.set(0, OFF);
        desk.set(1, RED);
        desk.apply(Request::SetLook { look: 0 }).unwrap();
        assert!(desk.changed());
        desk.lights = Recorder::default();

        desk.apply(Request::LoadScene { id }).unwrap();
        assert!(!desk.changed());
        assert_eq!(settings(&desk.state), [RED, Setting::default()]);
        assert_eq!(*desk.lights.looks.lock().unwrap(), [1]);
        assert_eq!(*desk.lights.lamps.lock().unwrap(), [(0, RED), (1, Setting::default())]);

        desk.apply(Request::LoadScene { id }).unwrap();
        assert_eq!(*desk.lights.looks.lock().unwrap(), [1], "the same look keeps rotating");
    }

    #[test]
    fn a_change_stays_out_of_the_scene_until_it_is_saved() {
        let mut desk = Desk::new();
        let id = desk.add("Party");
        desk.set(0, RED);
        assert_eq!(desk.store.scenes().unwrap()[0].scene.lamps["A"], Setting::default());

        desk.apply(Request::OverwriteScene { id }).unwrap();
        assert!(!desk.changed());
        assert_eq!(desk.store.scenes().unwrap()[0].scene.lamps["A"], RED);
    }

    #[test]
    fn colors_that_do_not_show_are_no_change() {
        let mut desk = Desk::new();
        desk.add("Party");
        desk.set(0, RED);
        assert!(desk.changed());
        desk.set(0, Setting { mode: Mode::Music, ..RED });
        assert!(!desk.changed());
    }

    #[test]
    fn a_scene_brings_back_its_ambience() {
        let mut desk = Desk::new();
        let calm = Setting { mode: Mode::Ambience, ..RED };
        desk.set(0, calm);
        desk.apply(Request::SetAmbience { ambience: 1 }).unwrap();
        let id = desk.add("Abend");
        assert!(desk.apply(Request::SetAmbience { ambience: 2 }).is_err());
        assert!(!desk.changed());

        desk.set(0, Setting { brightness: 7, ..calm });
        assert!(desk.changed());
        desk.set(0, Setting { color: [1, 2, 3], ..calm });
        assert!(!desk.changed(), "the color does not show");
        desk.apply(Request::SetAmbience { ambience: 0 }).unwrap();
        assert!(desk.changed());
        desk.lights = Recorder::default();

        desk.apply(Request::LoadScene { id }).unwrap();
        desk.apply(Request::LoadScene { id }).unwrap();
        assert_eq!(*desk.lights.ambiences.lock().unwrap(), [1], "the same ambience keeps running");
        assert_eq!(settings(&desk.state)[0], calm);

        let mut restarted = state(&["A", "B"], &["One", "Two"], vec![]);
        restarted.restore(&desk.state.snapshot());
        assert_eq!(restarted.ambience, 1);
    }

    #[test]
    fn an_ambience_that_no_lamp_shows_is_no_change() {
        let mut desk = Desk::new();
        desk.add("Party");
        desk.apply(Request::SetAmbience { ambience: 1 }).unwrap();
        assert!(!desk.changed());
    }

    #[test]
    fn scenes_from_before_ambiences_still_load() {
        let old = r#"{"look":"Two","lamps":{"A":{"mode":"static","color":[255,0,0],"brightness":100}}}"#;
        let scene = serde_json::from_str(old).unwrap();
        let mut state = state(&["A", "B"], &["One", "Two"], vec![SavedScene { id: 1, name: "Party".into(), scene }]);
        state.apply(Request::LoadScene { id: 1 }, &Recorder::default(), None).unwrap();
        assert_eq!((state.look, settings(&state)), (1, vec![RED, Setting::default()]));
        assert!(!state.view().changed);
    }

    #[test]
    fn scenes_can_be_renamed_and_deleted() {
        let mut desk = Desk::new();
        let (party, cinema) = (desk.add("Party"), desk.add(" Kino "));
        desk.apply(Request::RenameScene { id: party, name: "Fest".into() }).unwrap();
        desk.apply(Request::RenameScene { id: party, name: "Fest".into() }).unwrap();
        desk.apply(Request::DeleteScene { id: cinema }).unwrap();

        assert_eq!(desk.state.active, None);
        assert_eq!(desk.state.scenes, desk.store.scenes().unwrap());
        assert_eq!(desk.state.scenes.len(), 1);
        assert_eq!(desk.state.scenes[0].name, "Fest");
        assert!(desk.apply(Request::LoadScene { id: cinema }).is_err());
    }

    #[test]
    fn unusable_names_are_refused() {
        let mut desk = Desk::new();
        desk.add("Party");
        let kino = desk.add("Kino");
        for name in ["", "  ", "Party", " Party ", &"x".repeat(41)] {
            assert!(desk.apply(Request::AddScene { name: name.into() }).is_err(), "{name:?}");
            assert!(desk.apply(Request::RenameScene { id: kino, name: name.into() }).is_err(), "{name:?}");
        }
        assert_eq!(desk.store.scenes().unwrap().len(), 2);
    }

    #[test]
    fn without_a_file_the_lamps_still_work() {
        let mut state = state(&["A"], &["One"], vec![]);
        let lights = Recorder::default();
        state.apply(Request::SetLamp { lamp: 0, setting: RED }, &lights, None).unwrap();
        assert!(state.apply(Request::AddScene { name: "Party".into() }, &lights, None).is_err());
        assert!(state.scenes.is_empty());
    }

    #[test]
    fn a_restart_restores_the_unsaved_state() {
        let mut desk = Desk::new();
        let id = desk.add("Party");
        desk.set(1, RED);
        desk.apply(Request::SetLook { look: 1 }).unwrap();
        desk.store.save_snapshot(&desk.state.snapshot()).unwrap();

        let mut restarted = state(&["A", "B"], &["One", "Two"], desk.store.scenes().unwrap());
        restarted.restore(&desk.store.snapshot().unwrap().unwrap());
        assert_eq!(settings(&restarted), [Setting::default(), RED]);
        assert_eq!((restarted.look, restarted.active), (1, Some(id)));
        assert!(restarted.view().changed);
    }

    #[test]
    fn old_scenes_fit_other_lamps_and_looks() {
        let mut desk = Desk::new();
        desk.set(1, RED);
        desk.apply(Request::SetLook { look: 1 }).unwrap();
        let id = desk.add("Party");

        let mut later = state(&["B", "C"], &["Three"], desk.store.scenes().unwrap());
        later.apply(Request::LoadScene { id }, &Recorder::default(), None).unwrap();
        assert_eq!(settings(&later), [RED, Setting::default()]);
        assert_eq!(later.look, 0);
        assert!(!later.view().changed);
    }
}
