//! Keeps scenes and the last state in an SQLite file.

use crate::scene::{SavedScene, Scene, Snapshot};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::path::Path;

/// `scene` and `snapshot` hold JSON. The second table has a single row.
const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS scenes (
        id    INTEGER PRIMARY KEY AUTOINCREMENT,
        name  TEXT NOT NULL UNIQUE,
        scene TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS last_state (
        id       INTEGER PRIMARY KEY CHECK (id = 1),
        snapshot TEXT NOT NULL
    );
";

pub struct Store {
    connection: Connection,
}

impl Store {
    /// Creates the file if there is none.
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        Self::new(Connection::open(path)?)
    }

    #[cfg(test)]
    pub fn in_memory() -> Self {
        Self::new(Connection::open_in_memory().unwrap()).unwrap()
    }

    fn new(connection: Connection) -> rusqlite::Result<Self> {
        connection.execute_batch(SCHEMA)?;
        Ok(Self { connection })
    }

    /// All scenes, oldest first.
    pub fn scenes(&self) -> rusqlite::Result<Vec<SavedScene>> {
        self.connection
            .prepare("SELECT id, name, scene FROM scenes ORDER BY id")?
            .query_map([], |row| {
                Ok(SavedScene { id: row.get(0)?, name: row.get(1)?, scene: from_json(row, 2)? })
            })?
            .collect()
    }

    pub fn add(&self, name: &str, scene: &Scene) -> rusqlite::Result<i64> {
        self.connection
            .execute("INSERT INTO scenes (name, scene) VALUES (?1, ?2)", (name, to_json(scene)))?;
        Ok(self.connection.last_insert_rowid())
    }

    pub fn overwrite(&self, id: i64, scene: &Scene) -> rusqlite::Result<()> {
        self.connection
            .execute("UPDATE scenes SET scene = ?2 WHERE id = ?1", (id, to_json(scene)))?;
        Ok(())
    }

    pub fn rename(&self, id: i64, name: &str) -> rusqlite::Result<()> {
        self.connection.execute("UPDATE scenes SET name = ?2 WHERE id = ?1", (id, name))?;
        Ok(())
    }

    pub fn delete(&self, id: i64) -> rusqlite::Result<()> {
        self.connection.execute("DELETE FROM scenes WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn snapshot(&self) -> rusqlite::Result<Option<Snapshot>> {
        self.connection
            .query_row("SELECT snapshot FROM last_state", [], |row| from_json(row, 0))
            .optional()
    }

    pub fn save_snapshot(&self, snapshot: &Snapshot) -> rusqlite::Result<()> {
        self.connection.execute(
            "INSERT OR REPLACE INTO last_state (id, snapshot) VALUES (1, ?1)",
            [to_json(snapshot)],
        )?;
        Ok(())
    }
}

fn to_json(value: &impl Serialize) -> String {
    serde_json::to_string(value).expect("scenes are plain data")
}

fn from_json<T: DeserializeOwned>(row: &rusqlite::Row, column: usize) -> rusqlite::Result<T> {
    let json: String = row.get(column)?;
    serde_json::from_str(&json).map_err(|err| {
        rusqlite::Error::FromSqlConversionFailure(column, rusqlite::types::Type::Text, Box::new(err))
    })
}
