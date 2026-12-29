//! Talks to a running portal the way the page does.

use fl_web::{Mode, Setting, serve};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Page = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn start() -> (SocketAddr, Receiver<(usize, Setting)>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, changes) = channel();
    let labels = vec!["PAR 1".into(), "PAR 2".into()];
    tokio::spawn(serve(listener, labels, move |lamp, setting| sender.send((lamp, setting)).unwrap()));
    (address, changes)
}

async fn open(address: SocketAddr) -> Page {
    connect_async(format!("ws://{address}/ws")).await.unwrap().0
}

async fn state(page: &mut Page) -> Value {
    let message = timeout(Duration::from_secs(5), page.next()).await.expect("no state").unwrap().unwrap();
    serde_json::from_str(message.to_text().unwrap()).unwrap()
}

async fn send(page: &mut Page, text: String) {
    page.send(Message::text(text)).await.unwrap();
}

#[tokio::test]
async fn a_change_reaches_the_lamp_and_every_page() {
    let (address, changes) = start().await;
    let (mut phone, mut tablet) = (open(address).await, open(address).await);
    let music = json!({"label": "PAR 1", "mode": "music", "color": [255, 255, 255], "brightness": 255});
    assert_eq!(state(&mut phone).await[0], music);
    assert_eq!(state(&mut tablet).await[0], music);

    let change = json!({"lamp": 1, "mode": "static", "color": [255, 0, 0], "brightness": 100});
    send(&mut phone, change.to_string()).await;

    for page in [&mut phone, &mut tablet] {
        let state = state(page).await;
        assert_eq!(state[0], music);
        assert_eq!(state[1], json!({"label": "PAR 2", "mode": "static", "color": [255, 0, 0], "brightness": 100}));
    }
    let expected = Setting { mode: Mode::Static, color: [255, 0, 0], brightness: 100 };
    assert_eq!(changes.try_iter().collect::<Vec<_>>(), [(1, expected)]);
}

#[tokio::test]
async fn bad_messages_are_ignored() {
    let (address, changes) = start().await;
    let mut page = open(address).await;
    state(&mut page).await;

    send(&mut page, "nonsense".into()).await;
    send(&mut page, json!({"lamp": 0, "mode": "static", "color": [256, 0, 0], "brightness": 1}).to_string()).await;
    send(&mut page, json!({"lamp": 9, "mode": "off", "color": [0, 0, 0], "brightness": 1}).to_string()).await;
    send(&mut page, json!({"lamp": 0, "mode": "off", "color": [0, 0, 0], "brightness": 1}).to_string()).await;

    assert_eq!(state(&mut page).await[0]["mode"], "off");
    assert_eq!(changes.try_iter().count(), 1);
}
