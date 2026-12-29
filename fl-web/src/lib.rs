//! Web portal: serves the page and keeps every open page in sync over a WebSocket.

mod lamp;

pub use lamp::{Lamp, Mode, Setting};

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::header;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use serde::Deserialize;
use std::io;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::watch;

/// Puts a changed setting on the lamp with that index.
type OnChange = Box<dyn Fn(usize, Setting) + Send + Sync>;

struct Portal {
    lamps: watch::Sender<Vec<Lamp>>,
    on_change: OnChange,
}

/// Sent by the page: the new setting of one lamp.
#[derive(Deserialize)]
struct Change {
    lamp: usize,
    #[serde(flatten)]
    setting: Setting,
}

/// Serves the portal on `listener` until it fails. Every lamp starts on music.
/// `on_change` is called for each change made on a page, one at a time.
pub async fn serve(
    listener: TcpListener,
    labels: Vec<String>,
    on_change: impl Fn(usize, Setting) + Send + Sync + 'static,
) -> io::Result<()> {
    let lamps = labels
        .into_iter()
        .map(|label| Lamp { label, setting: Setting::default() })
        .collect();
    let portal = Arc::new(Portal { lamps: watch::Sender::new(lamps), on_change: Box::new(on_change) });
    let app = Router::new()
        .route("/", get(page))
        .route("/ws", get(connect))
        .with_state(portal);
    axum::serve(listener, app).await
}

/// `no-cache`, so that phones load the new page after an update.
async fn page() -> impl IntoResponse {
    ([(header::CACHE_CONTROL, "no-cache")], Html(include_str!("index.html")))
}

async fn connect(upgrade: WebSocketUpgrade, State(portal): State<Arc<Portal>>) -> impl IntoResponse {
    upgrade.on_upgrade(|socket| talk(socket, portal))
}

/// Sends the full state at first and after every change, and takes changes, until the page leaves.
async fn talk(mut socket: WebSocket, portal: Arc<Portal>) {
    let mut lamps = portal.lamps.subscribe();
    lamps.mark_changed();
    loop {
        tokio::select! {
            changed = lamps.changed() => {
                if changed.is_err() { return }
                let state = serde_json::to_string(&*lamps.borrow_and_update())
                    .expect("lamps are plain data");
                if socket.send(Message::text(state)).await.is_err() { return }
            }
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => match serde_json::from_str(&text) {
                    Ok(change) => portal.apply(change),
                    Err(err) => eprintln!("Portal: ignored message: {err}"),
                },
                Some(Ok(_)) => {}
                Some(Err(_)) | None => return,
            }
        }
    }
}

impl Portal {
    /// Calls `on_change` under the lock, so the lamps end up like the pages
    /// even when two phones change the same lamp at once.
    fn apply(&self, change: Change) {
        self.lamps.send_if_modified(|lamps| {
            let Some(lamp) = lamps.get_mut(change.lamp) else {
                eprintln!("Portal: there is no lamp {}", change.lamp);
                return false;
            };
            lamp.setting = change.setting;
            (self.on_change)(change.lamp, change.setting);
            true
        });
    }
}
