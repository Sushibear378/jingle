use anyhow::Result;
use parking_lot::Mutex;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::path::Path;

const SCHEMA_VERSION: i32 = 3;

pub struct Db {
    conn: Mutex<Connection>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CachedTask {
    pub id: String,
    pub title: String,
    pub notes: Option<String>,
    pub due: Option<String>,
    pub status: String,
    pub position: Option<String>,
    pub parent: Option<String>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;

        let current: i32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if current < SCHEMA_VERSION {
            conn.execute_batch(&format!(
                r#"
                DROP TABLE IF EXISTS tasks;
                CREATE TABLE tasks (
                    id TEXT PRIMARY KEY,
                    title TEXT NOT NULL,
                    notes TEXT,
                    due TEXT,
                    status TEXT NOT NULL,
                    position TEXT,
                    parent TEXT
                );
                CREATE INDEX idx_tasks_due ON tasks(due);
                PRAGMA user_version = {SCHEMA_VERSION};
                "#
            ))?;
        }
        Ok(Self { conn: Mutex::new(conn) })
    }

    pub fn replace_all(&self, snapshot: &[CachedTask]) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM tasks", [])?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO tasks (id, title, notes, due, status, position, parent)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for t in snapshot {
                stmt.execute(params![
                    t.id, t.title, t.notes, t.due, t.status, t.position, t.parent,
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_task(&self, id: &str) -> Result<()> {
        self.conn.lock().execute("DELETE FROM tasks WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_active_sorted(&self) -> Result<Vec<CachedTask>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, title, notes, due, status, position, parent
             FROM tasks
             WHERE status != 'completed'
             ORDER BY (due IS NULL), due ASC, position ASC",
        )?;
        let rows = stmt
            .query_map([], map_task)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_task(&self, id: &str) -> Result<Option<CachedTask>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT id, title, notes, due, status, position, parent
             FROM tasks WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], map_task)?;
        Ok(rows.next().transpose()?)
    }

    pub fn update_fields(
        &self,
        id: &str,
        title: &str,
        notes: Option<&str>,
        due: Option<&str>,
    ) -> Result<()> {
        self.conn.lock().execute(
            "UPDATE tasks SET title = ?2, notes = ?3, due = ?4 WHERE id = ?1",
            params![id, title, notes, due],
        )?;
        Ok(())
    }
}

fn map_task(r: &rusqlite::Row<'_>) -> rusqlite::Result<CachedTask> {
    Ok(CachedTask {
        id: r.get(0)?,
        title: r.get(1)?,
        notes: r.get(2)?,
        due: r.get(3)?,
        status: r.get(4)?,
        position: r.get(5)?,
        parent: r.get(6)?,
    })
}
