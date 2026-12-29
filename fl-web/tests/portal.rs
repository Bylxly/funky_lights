//! Talks to a running portal the way the page does.

use fl_web::{Lights, Look, Mode, Setting, serve};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Page = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Debug, PartialEq)]
enum Light {
    Lamp(usize, Setting),
    Look(usize),
    Ambience(usize),
}

struct Recorder(Sender<Light>);

impl Lights for Recorder {
    fn set_lamp(&self, lamp: usize, setting: Setting) {
        self.0.send(Light::Lamp(lamp, setting)).unwrap();
    }
    fn set_look(&self, look: usize) {
        self.0.send(Light::Look(look)).unwrap();
    }
    fn set_ambience(&self, ambience: usize) {
        self.0.send(Light::Ambience(ambience)).unwrap();
    }
}

struct Running {
    address: SocketAddr,
    lights: Receiver<Light>,
    server: JoinHandle<()>,
}

async fn start(database: &Path) -> Running {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, lights) = channel();
    let labels = vec!["PAR 1".into(), "PAR 2".into()];
    let look = |name: &str| Look { name: name.into(), colors: vec![[1, 2, 3, 4]] };
    let looks = vec![look("Rot-Blau"), look("Neon")];
    let ambiences = vec![look("Kaminfeuer"), look("Ozean")];
    let database = database.to_owned();
    let server = tokio::spawn(async move {
        serve(listener, labels, looks, ambiences, &database, Recorder(sender)).await.unwrap();
    });
    Running { address, lights, server }
}

/// A database file of its own for each test.
fn new_database(test: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{test}.db"));
    let _ = std::fs::remove_file(&path);
    path
}

async fn open(address: SocketAddr) -> Page {
    connect_async(format!("ws://{address}/ws")).await.unwrap().0
}

async fn receive(page: &mut Page) -> Value {
    let message = timeout(Duration::from_secs(5), page.next()).await.expect("no answer").unwrap().unwrap();
    serde_json::from_str(message.to_text().unwrap()).unwrap()
}

async fn send(page: &mut Page, request: Value) {
    page.send(Message::text(request.to_string())).await.unwrap();
}

fn static_lamp(lamp: usize) -> Value {
    json!({"action": "set_lamp", "lamp": lamp, "mode": "static", "color": [255, 0, 0], "brightness": 100})
}

const RED: Setting = Setting { mode: Mode::Static, color: [255, 0, 0], brightness: 100 };

#[tokio::test]
async fn a_change_reaches_the_lamp_and_every_page() {
    let portal = start(&new_database("change")).await;
    let (mut phone, mut tablet) = (open(portal.address).await, open(portal.address).await);
    let music = json!({"label": "PAR 1", "mode": "music", "color": [255, 255, 255], "brightness": 255});
    assert_eq!(receive(&mut phone).await["lamps"][0], music);
    assert_eq!(receive(&mut tablet).await["lamps"][0], music);
    portal.lights.try_iter().for_each(drop);

    send(&mut phone, static_lamp(1)).await;

    for page in [&mut phone, &mut tablet] {
        let state = receive(page).await;
        assert_eq!(state["lamps"][0], music);
        assert_eq!(
            state["lamps"][1],
            json!({"label": "PAR 2", "mode": "static", "color": [255, 0, 0], "brightness": 100})
        );
    }
    assert_eq!(portal.lights.try_iter().collect::<Vec<_>>(), [Light::Lamp(1, RED)]);
}

#[tokio::test]
async fn bad_messages_are_ignored() {
    let portal = start(&new_database("bad")).await;
    let mut page = open(portal.address).await;
    receive(&mut page).await;
    portal.lights.try_iter().for_each(drop);

    page.send(Message::text("nonsense")).await.unwrap();
    let mut too_bright = static_lamp(0);
    too_bright["brightness"] = json!(256);
    send(&mut page, too_bright).await;
    send(&mut page, static_lamp(9)).await;
    assert!(receive(&mut page).await["error"].is_string());
    send(&mut page, json!({"action": "set_look", "look": 9})).await;
    assert!(receive(&mut page).await["error"].is_string());
    send(&mut page, static_lamp(0)).await;

    assert_eq!(receive(&mut page).await["lamps"][0]["mode"], "static");
    assert_eq!(portal.lights.try_iter().count(), 1);
}

#[tokio::test]
async fn scenes_and_the_last_state_survive_a_restart() {
    let database = new_database("restart");
    let portal = start(&database).await;
    let mut page = open(portal.address).await;
    receive(&mut page).await;
    send(&mut page, json!({"action": "add_scene", "name": "Party"})).await;
    let state = receive(&mut page).await;
    let id = state["active"].clone();
    assert_eq!(state["scenes"], json!([{"id": id, "name": "Party"}]));
    send(&mut page, static_lamp(1)).await;
    receive(&mut page).await;
    send(&mut page, json!({"action": "set_look", "look": 1})).await;
    receive(&mut page).await;
    send(&mut page, json!({"action": "set_ambience", "ambience": 1})).await;
    assert_eq!(receive(&mut page).await["ambience"], 1);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    portal.server.abort();

    let portal = start(&database).await;
    let mut page = open(portal.address).await;
    let state = receive(&mut page).await;
    assert_eq!(
        portal.lights.try_iter().collect::<Vec<_>>(),
        [Light::Look(1), Light::Ambience(1), Light::Lamp(0, Setting::default()), Light::Lamp(1, RED)]
    );
    assert_eq!((&state["active"], &state["changed"]), (&id, &json!(true)));

    send(&mut page, json!({"action": "load_scene", "id": id})).await;
    let state = receive(&mut page).await;
    assert_eq!((&state["look"], &state["changed"]), (&json!(0), &json!(false)));
    assert_eq!(state["lamps"][1]["mode"], "music");
}

#[tokio::test]
async fn an_unusable_file_does_not_stop_the_lamps() {
    let database = new_database("broken");
    std::fs::write(&database, "this is no database, but long enough to look like one".repeat(20)).unwrap();
    let portal = start(&database).await;
    let mut page = open(portal.address).await;
    receive(&mut page).await;
    send(&mut page, json!({"action": "add_scene", "name": "Party"})).await;
    assert!(receive(&mut page).await["error"].is_string());
    send(&mut page, static_lamp(0)).await;
    assert_eq!(receive(&mut page).await["lamps"][0]["mode"], "static");
}
