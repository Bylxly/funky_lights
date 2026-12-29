//! Web portal: serves the page and keeps every open page in sync over a WebSocket.
//! Scenes and the last state are kept in an SQLite file.

mod lamp;
mod scene;
mod state;
mod store;

pub use lamp::{Lamp, Mode, Setting};
pub use state::{Lights, Look};

use axum::Router;
use axum::extract::State as Shared;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::header;
use axum::response::{Html, IntoResponse};
use axum::routing::get;
use scene::{SavedScene, Snapshot};
use serde_json::json;
use state::{Request, State};
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use store::Store;
use tokio::net::TcpListener;
use tokio::sync::watch;

/// The last state is written at most this often, which spares the SD card
/// while someone moves a slider.
const SAVE_INTERVAL: Duration = Duration::from_secs(1);

struct Portal {
    state: watch::Sender<State>,
    lights: Box<dyn Lights>,
    /// `None` if the file cannot be used; the lamps work without it.
    store: Option<Mutex<Store>>,
}

/// Serves the portal on `listener` until it fails. Puts the lamps back to what
/// they did last according to the file at `database`, or else on music.
/// `looks` and `ambiences` must not be empty.
pub async fn serve(
    listener: TcpListener,
    labels: Vec<String>,
    looks: Vec<Look>,
    ambiences: Vec<Look>,
    database: &Path,
    lights: impl Lights + 'static,
) -> io::Result<()> {
    let (store, scenes, snapshot) = match load(database) {
        Ok((store, scenes, snapshot)) => (Some(Mutex::new(store)), scenes, snapshot),
        Err(err) => {
            eprintln!("Portal: cannot use {}, scenes are off: {err}", database.display());
            (None, Vec::new(), None)
        }
    };
    let mut state = State::new(labels, looks, ambiences, scenes);
    if let Some(snapshot) = &snapshot {
        state.restore(snapshot);
    }
    state.send_all(&lights);

    let portal = Arc::new(Portal { state: watch::Sender::new(state), lights: Box::new(lights), store });
    tokio::spawn(keep_last_state(Arc::clone(&portal), snapshot));
    let app = Router::new()
        .route("/", get(page))
        .route("/ws", get(connect))
        .with_state(portal);
    axum::serve(listener, app).await
}

fn load(database: &Path) -> rusqlite::Result<(Store, Vec<SavedScene>, Option<Snapshot>)> {
    let store = Store::open(database)?;
    let scenes = store.scenes()?;
    let snapshot = store.snapshot()?;
    Ok((store, scenes, snapshot))
}

/// Writes the state down after changes, so the next start continues with it.
async fn keep_last_state(portal: Arc<Portal>, mut saved: Option<Snapshot>) {
    let Some(store) = &portal.store else { return };
    let mut state = portal.state.subscribe();
    while state.changed().await.is_ok() {
        tokio::time::sleep(SAVE_INTERVAL).await;
        let snapshot = state.borrow_and_update().snapshot();
        if saved.as_ref() == Some(&snapshot) {
            continue;
        }
        match store.lock().unwrap().save_snapshot(&snapshot) {
            Ok(()) => saved = Some(snapshot),
            Err(err) => eprintln!("Portal: the last state was not saved: {err}"),
        }
    }
}

/// `no-cache`, so that phones load the new page after an update.
async fn page() -> impl IntoResponse {
    ([(header::CACHE_CONTROL, "no-cache")], Html(include_str!("index.html")))
}

async fn connect(upgrade: WebSocketUpgrade, Shared(portal): Shared<Arc<Portal>>) -> impl IntoResponse {
    upgrade.on_upgrade(|socket| talk(socket, portal))
}

/// Sends the full state at first and after every change, and takes requests, until the page
/// leaves. A request that fails is answered with an error, only on the page it came from.
async fn talk(mut socket: WebSocket, portal: Arc<Portal>) {
    let mut state = portal.state.subscribe();
    state.mark_changed();
    loop {
        let answer = tokio::select! {
            changed = state.changed() => {
                if changed.is_err() { return }
                serde_json::to_string(&state.borrow_and_update().view()).expect("the state is plain data")
            }
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) => match serde_json::from_str(&text) {
                    Ok(request) => match portal.apply(request) {
                        Ok(()) => continue,
                        Err(error) => json!({ "error": error }).to_string(),
                    },
                    Err(err) => {
                        eprintln!("Portal: ignored message: {err}");
                        continue;
                    }
                },
                Some(Ok(_)) => continue,
                Some(Err(_)) | None => return,
            }
        };
        if socket.send(Message::text(answer)).await.is_err() { return }
    }
}

impl Portal {
    /// Changes the lights under the lock, so the lamps end up like the pages
    /// even when two phones change the same lamp at once.
    fn apply(&self, request: Request) -> Result<(), String> {
        let mut result = Ok(());
        self.state.send_if_modified(|state| {
            let store = self.store.as_ref().map(|store| store.lock().unwrap());
            result = state.apply(request, &*self.lights, store.as_deref());
            result.is_ok()
        });
        result
    }
}
