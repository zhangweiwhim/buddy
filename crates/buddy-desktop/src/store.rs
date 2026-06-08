//! SQLite-backed persistence for chat sessions and their messages.
//!
//! Database lives at `<config_dir>/cyber-buddy/sessions.db` (alongside the
//! TOML config). Schema is auto-created on first open.

use rusqlite::{params, Connection, OptionalExtension, Result};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Store {
    conn: Connection,
}

#[derive(Clone, Debug)]
#[allow(dead_code)] // timestamps surfaced for future UI (e.g. last-active sort)
pub struct SessionMeta {
    pub id: String,
    pub title: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub persona_id: Option<String>,
    pub pinned: bool,
    pub tag: String,
}

#[derive(Clone, Debug)]
pub struct Persona {
    pub id: String,
    pub name: String,
    pub system_prompt: String,
    pub icon: String, // single-char emoji/initial; may be empty
}

#[derive(Clone, Debug)]
#[allow(dead_code)] // seq is reserved for future ordering / edit features
pub struct MessageRecord {
    pub seq: i64,
    pub role: String, // "user" | "assistant"
    pub content: String,
    pub created_at: i64, // unix seconds
}

#[derive(Clone, Debug)]
#[allow(dead_code)] // seq surfaced for future click-to-scroll-to-message
pub struct SearchHit {
    pub session_id: String,
    pub session_title: String,
    pub seq: i64,
    pub role: String,
    pub content: String,
    pub created_at: i64,
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS sessions (
    id TEXT PRIMARY KEY,
    title TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    role TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_msgs_session ON messages(session_id, seq);
CREATE TABLE IF NOT EXISTS personas (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    system_prompt TEXT NOT NULL,
    icon TEXT NOT NULL DEFAULT '',
    created_at INTEGER NOT NULL
);
"#;

impl Store {
    pub fn open() -> Result<Self> {
        let path = db_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(&path)?;
        conn.execute_batch(SCHEMA)?;
        // Pragmas: WAL improves write concurrency, foreign_keys is good hygiene.
        // busy_timeout makes a contended write (e.g. a second app instance, or
        // the WAL auto-checkpoint holding the lock) wait-and-retry for up to 5s
        // instead of failing instantly with SQLITE_BUSY and silently dropping
        // the write.
        let _ = conn.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; \
             PRAGMA synchronous=NORMAL; PRAGMA busy_timeout=5000;",
        );

        // Schema migration: add sessions.persona_id if it doesn't exist yet
        // (databases created before personas existed).
        let has_persona_col: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name = 'persona_id'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(1);
        if has_persona_col == 0 {
            conn.execute("ALTER TABLE sessions ADD COLUMN persona_id TEXT", [])?;
        }

        // Schema migration: add sessions.pinned for the "stick session to
        // top" feature.
        let has_pinned_col: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name = 'pinned'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(1);
        if has_pinned_col == 0 {
            conn.execute(
                "ALTER TABLE sessions ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }

        let has_tag_col: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM pragma_table_info('sessions') WHERE name = 'tag'",
                [],
                |row| row.get(0),
            )
            .unwrap_or(1);
        if has_tag_col == 0 {
            conn.execute(
                "ALTER TABLE sessions ADD COLUMN tag TEXT NOT NULL DEFAULT ''",
                [],
            )?;
        }

        Ok(Self { conn })
    }

    pub fn create_session(&self, title: &str, persona_id: Option<&str>) -> Result<String> {
        let id = new_id();
        let now = epoch_secs();
        self.conn.execute(
            "INSERT INTO sessions (id, title, created_at, updated_at, persona_id) \
             VALUES (?, ?, ?, ?, ?)",
            params![id, title, now, now, persona_id],
        )?;
        Ok(id)
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionMeta>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, created_at, updated_at, persona_id, pinned, tag \
             FROM sessions \
             ORDER BY pinned DESC, updated_at DESC LIMIT 100",
        )?;
        let rows = stmt.query_map([], |row| {
            let pinned_i: i64 = row.get(5).unwrap_or(0);
            Ok(SessionMeta {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: row.get(2)?,
                updated_at: row.get(3)?,
                persona_id: row.get(4)?,
                pinned: pinned_i != 0,
                tag: row.get::<_, String>(6).unwrap_or_default(),
            })
        })?;
        Ok(rows.filter_map(std::result::Result::ok).collect())
    }

    pub fn set_session_pinned(&self, id: &str, pinned: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET pinned = ? WHERE id = ?",
            params![if pinned { 1 } else { 0 }, id],
        )?;
        Ok(())
    }

    pub fn set_session_tag(&self, id: &str, tag: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET tag = ? WHERE id = ?",
            params![tag, id],
        )?;
        Ok(())
    }

    #[allow(dead_code)] // reserved for future tag management UI
    pub fn list_tags(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT tag FROM sessions WHERE tag != '' ORDER BY tag",
        )?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        Ok(rows.filter_map(std::result::Result::ok).collect())
    }

    #[allow(dead_code)] // reserved for "change session's persona mid-conversation" UI
    pub fn set_session_persona(&self, session_id: &str, persona_id: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET persona_id = ? WHERE id = ?",
            params![persona_id, session_id],
        )?;
        Ok(())
    }

    // ───────────────────────── personas ─────────────────────────

    pub fn create_persona(&self, name: &str, prompt: &str, icon: &str) -> Result<String> {
        let id = new_id();
        let now = epoch_secs();
        self.conn.execute(
            "INSERT INTO personas (id, name, system_prompt, icon, created_at) \
             VALUES (?, ?, ?, ?, ?)",
            params![id, name, prompt, icon, now],
        )?;
        Ok(id)
    }

    pub fn list_personas(&self) -> Result<Vec<Persona>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, system_prompt, icon FROM personas ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(Persona {
                id: row.get(0)?,
                name: row.get(1)?,
                system_prompt: row.get(2)?,
                icon: row.get(3)?,
            })
        })?;
        Ok(rows.filter_map(std::result::Result::ok).collect())
    }

    pub fn update_persona(
        &self,
        id: &str,
        name: &str,
        prompt: &str,
        icon: &str,
    ) -> Result<()> {
        self.conn.execute(
            "UPDATE personas SET name = ?, system_prompt = ?, icon = ? WHERE id = ?",
            params![name, prompt, icon, id],
        )?;
        Ok(())
    }

    pub fn delete_persona(&self, id: &str) -> Result<()> {
        // Atomic (mirrors delete_session): a failure between the detach and the
        // DELETE would otherwise leave sessions detached but the persona still
        // listed — a partial, inconsistent state.
        let tx = self.conn.unchecked_transaction()?;
        // Detach any sessions still pointing at this persona.
        tx.execute(
            "UPDATE sessions SET persona_id = NULL WHERE persona_id = ?",
            params![id],
        )?;
        tx.execute("DELETE FROM personas WHERE id = ?", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn rename_session(&self, id: &str, title: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE sessions SET title = ?, updated_at = ? WHERE id = ?",
            params![title, epoch_secs(), id],
        )?;
        Ok(())
    }

    pub fn delete_session(&self, id: &str) -> Result<()> {
        // Atomic: a failure between the two DELETEs (busy / disk-full / crash)
        // would otherwise leave a message-less ghost session the UI still lists.
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM messages WHERE session_id = ?", params![id])?;
        tx.execute("DELETE FROM sessions WHERE id = ?", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn append_message(&self, session_id: &str, role: &str, content: &str) -> Result<()> {
        let now = epoch_secs();
        let next_seq: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE session_id = ?",
                params![session_id],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or(1);
        self.conn.execute(
            "INSERT INTO messages (session_id, seq, role, content, created_at) \
             VALUES (?, ?, ?, ?, ?)",
            params![session_id, next_seq, role, content, now],
        )?;
        self.conn.execute(
            "UPDATE sessions SET updated_at = ? WHERE id = ?",
            params![now, session_id],
        )?;
        Ok(())
    }

    pub fn load_messages(&self, session_id: &str) -> Result<Vec<MessageRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT seq, role, content, created_at FROM messages \
             WHERE session_id = ? ORDER BY seq ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |row| {
            Ok(MessageRecord {
                seq: row.get(0)?,
                role: row.get(1)?,
                content: row.get(2)?,
                created_at: row.get(3)?,
            })
        })?;
        Ok(rows.filter_map(std::result::Result::ok).collect())
    }

    /// Substring search across all messages, newest-first. Escapes `%` / `_`
    /// in the user query so they're matched literally.
    pub fn search(&self, query: &str) -> Result<Vec<SearchHit>> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let escaped = q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
        let pattern = format!("%{}%", escaped);
        let mut stmt = self.conn.prepare(
            "SELECT m.session_id, s.title, m.seq, m.role, m.content, m.created_at \
             FROM messages m \
             JOIN sessions s ON s.id = m.session_id \
             WHERE m.content LIKE ? ESCAPE '\\' \
             ORDER BY m.created_at DESC, m.seq DESC LIMIT 60",
        )?;
        let rows = stmt.query_map(params![pattern], |row| {
            Ok(SearchHit {
                session_id: row.get(0)?,
                session_title: row.get(1)?,
                seq: row.get(2)?,
                role: row.get(3)?,
                content: row.get(4)?,
                created_at: row.get(5)?,
            })
        })?;
        Ok(rows.filter_map(std::result::Result::ok).collect())
    }

    /// Replace all messages of a session with `msgs` (role, content,
    /// created_at). Used by regen + delete flows to keep DB in sync with
    /// in-memory state. Each message keeps its ORIGINAL created_at — the prior
    /// version hard-coded `now` for every row, so editing/regenerating a session
    /// stamped its whole history with the moment of the edit and lost the real
    /// per-message timestamps. Only sessions.updated_at uses `now`.
    pub fn replace_messages(
        &self,
        session_id: &str,
        msgs: &[(String, String, i64)],
    ) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM messages WHERE session_id = ?", params![session_id])?;
        for (i, (role, content, created_at)) in msgs.iter().enumerate() {
            tx.execute(
                "INSERT INTO messages (session_id, seq, role, content, created_at) \
                 VALUES (?, ?, ?, ?, ?)",
                params![session_id, (i + 1) as i64, role, content, created_at],
            )?;
        }
        tx.execute(
            "UPDATE sessions SET updated_at = ? WHERE id = ?",
            params![epoch_secs(), session_id],
        )?;
        tx.commit()?;
        Ok(())
    }
}

fn db_path() -> PathBuf {
    let base = dirs::config_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("cyber-buddy").join("sessions.db")
}

fn new_id() -> String {
    let ts = epoch_millis();
    let r: u32 = fastrand::u32(..);
    format!("{ts}-{r:08x}")
}

fn epoch_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn epoch_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
