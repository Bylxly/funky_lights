//! Connects the web portal to the light engine.

use fl_config::Fixture;
use fl_config::ambience::Ambience;
use fl_config::look::MusicLook;
use fl_engine::scene::Scene;
use fl_engine::{EngineHandle, LampLight, StaticLight};
use fl_web::{Lights, Look, Mode, Setting};
use std::io;
use std::net::{IpAddr, UdpSocket};
use std::path::Path;
use std::sync::Arc;
use tokio::net::TcpListener;

const PORT: u16 = 8080;
/// Saved scenes and the last state, next to `config/`.
const DATABASE: &str = "funky_lights.db";

struct EngineLights {
    engine: EngineHandle,
    fixtures: Vec<Arc<Fixture>>,
    looks: Vec<MusicLook>,
    ambiences: Vec<Ambience>,
}

impl Lights for EngineLights {
    fn set_lamp(&self, lamp: usize, setting: Setting) {
        self.engine.set_lamp(lamp, lamp_light(setting));
    }

    fn set_look(&self, look: usize) {
        self.engine.set_scene(Scene::from_look(&self.looks[look], &self.fixtures));
    }

    fn set_ambience(&self, ambience: usize) {
        self.engine.set_ambience(self.ambiences[ambience].clone());
    }
}

/// Serves the portal to the whole network; blocks until it fails.
pub fn run(
    fixtures: Vec<Arc<Fixture>>,
    looks: Vec<MusicLook>,
    ambiences: Vec<Ambience>,
    engine: EngineHandle,
) -> io::Result<()> {
    let labels = fixtures.iter().map(|fixture| fixture.label.clone()).collect();
    let shown_looks = looks
        .iter()
        .map(|look| Look {
            name: look.name.clone(),
            colors: look.roles.iter().map(|role| role.color).collect(),
        })
        .collect();
    let shown_ambiences = ambiences
        .iter()
        .map(|ambience| Look { name: ambience.name.clone(), colors: ambience.colors.clone() })
        .collect();
    tokio::runtime::Runtime::new()?.block_on(async {
        let listener = TcpListener::bind(("0.0.0.0", PORT)).await?;
        println!("Portal: http://localhost:{PORT}");
        if let Some(ip) = lan_ip() {
            println!("Portal am Handy: http://{ip}:{PORT}");
        }
        let lights = EngineLights { engine, fixtures, looks, ambiences };
        fl_web::serve(listener, labels, shown_looks, shown_ambiences, Path::new(DATABASE), lights).await
    })
}

fn lamp_light(setting: Setting) -> LampLight {
    match setting.mode {
        Mode::Music => LampLight::Music,
        Mode::Ambience => LampLight::Ambience { brightness: setting.brightness },
        Mode::Static => LampLight::Static(StaticLight { color: setting.rgbw(), brightness: setting.brightness }),
        Mode::Off => LampLight::Static(StaticLight { color: (0, 0, 0, 0), brightness: 0 }),
    }
}

/// The address other devices reach this computer at. Connecting a UDP socket
/// only picks the network interface, it sends nothing.
fn lan_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_gives_the_right_light() {
        let setting = |mode| Setting { mode, color: [255, 55, 55], brightness: 80 };
        assert_eq!(lamp_light(setting(Mode::Music)), LampLight::Music);
        assert_eq!(lamp_light(setting(Mode::Ambience)), LampLight::Ambience { brightness: 80 });
        assert_eq!(
            lamp_light(setting(Mode::Static)),
            LampLight::Static(StaticLight { color: (200, 0, 0, 55), brightness: 80 })
        );
        assert_eq!(
            lamp_light(setting(Mode::Off)),
            LampLight::Static(StaticLight { color: (0, 0, 0, 0), brightness: 0 })
        );
    }
}
