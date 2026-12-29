//! Connects the web portal to the light engine.

use fl_engine::{EngineHandle, StaticLight};
use fl_web::{Mode, Setting};
use std::io;
use std::net::{IpAddr, UdpSocket};
use tokio::net::TcpListener;

const PORT: u16 = 8080;

/// Serves the portal to the whole network; blocks until it fails.
pub fn run(labels: Vec<String>, engine: EngineHandle) -> io::Result<()> {
    tokio::runtime::Runtime::new()?.block_on(async {
        let listener = TcpListener::bind(("0.0.0.0", PORT)).await?;
        println!("Portal: http://localhost:{PORT}");
        if let Some(ip) = lan_ip() {
            println!("Portal am Handy: http://{ip}:{PORT}");
        }
        fl_web::serve(listener, labels, move |lamp, setting| {
            engine.set_lamp(lamp, static_light(setting))
        })
        .await
    })
}

fn static_light(setting: Setting) -> Option<StaticLight> {
    match setting.mode {
        Mode::Music => None,
        Mode::Static => Some(StaticLight { color: setting.rgbw(), brightness: setting.brightness }),
        Mode::Off => Some(StaticLight { color: (0, 0, 0, 0), brightness: 0 }),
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
        assert_eq!(static_light(setting(Mode::Music)), None);
        assert_eq!(
            static_light(setting(Mode::Static)),
            Some(StaticLight { color: (200, 0, 0, 55), brightness: 80 })
        );
        assert_eq!(
            static_light(setting(Mode::Off)),
            Some(StaticLight { color: (0, 0, 0, 0), brightness: 0 })
        );
    }
}
