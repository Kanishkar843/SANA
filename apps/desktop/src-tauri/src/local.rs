//! Deterministic, local-only command handling and app-owned records.

use chrono::{DateTime, Local as LocalClock, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::{fs, path::Path, time::Duration};

#[path = "local/filesystem.rs"]
mod filesystem;
#[path = "local/grammar.rs"]
mod grammar;

use filesystem::{checked_root, display_path, launch, open_in_explorer, reopen_root, FileSearch};
use grammar::{calculate, parse, reminder_parts, Intent};

const MAX_TEXT: usize = 400;

#[derive(Serialize)]
pub struct LocalSettings {
    pub retention_days: u32,
}

#[derive(Serialize)]
pub struct Reminder {
    pub id: i64,
    pub text: String,
    pub due_at: i64,
}

pub struct Local {
    db: Connection,
}

impl Local {
    pub fn open(app_data_dir: &Path) -> Result<Self, String> {
        fs::create_dir_all(app_data_dir)
            .map_err(|_| "SANA could not open its local data folder.")?;
        Self::from_connection(
            Connection::open(app_data_dir.join("local.sqlite")).map_err(db_error)?,
        )
    }

    fn from_connection(db: Connection) -> Result<Self, String> {
        db.busy_timeout(Duration::from_secs(2)).map_err(db_error)?;
        db.execute_batch(
            "PRAGMA secure_delete = ON;
             CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS approved_roots (
                path TEXT PRIMARY KEY COLLATE NOCASE
             );
             CREATE TABLE IF NOT EXISTS notes (
                id INTEGER PRIMARY KEY,
                text TEXT NOT NULL,
                created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS reminders (
                id INTEGER PRIMARY KEY,
                text TEXT NOT NULL,
                due_at INTEGER NOT NULL,
                delivered INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS reminder_due ON reminders(delivered, due_at);
             CREATE TABLE IF NOT EXISTS audit (
                action TEXT NOT NULL,
                created_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS conversation (
                id INTEGER PRIMARY KEY,
                user TEXT NOT NULL,
                assistant TEXT NOT NULL,
                created_at INTEGER NOT NULL
             );
             INSERT OR IGNORE INTO settings VALUES ('retention_days', 30);",
        )
        .map_err(db_error)?;
        let local = Self { db };
        local.prune()?;
        Ok(local)
    }

    /// Call only with a folder chosen in a trusted native picker.
    pub fn approve_root(&mut self, path: &Path) -> Result<String, String> {
        let canonical = checked_root(path)?;
        let display = display_path(&canonical);
        self.db
            .execute(
                "INSERT OR IGNORE INTO approved_roots(path) VALUES (?1)",
                [&display],
            )
            .map_err(db_error)?;
        self.audit("approve_folder")?;
        Ok(display)
    }

    pub fn roots(&self) -> Result<Vec<String>, String> {
        let mut statement = self
            .db
            .prepare("SELECT path FROM approved_roots ORDER BY path")
            .map_err(db_error)?;
        let rows = statement
            .query_map([], |row| row.get(0))
            .map_err(db_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_error)
    }

    pub fn remove_root(&mut self, display: &str) -> Result<(), String> {
        self.db
            .execute("DELETE FROM approved_roots WHERE path = ?1", [display])
            .map_err(db_error)?;
        self.audit("remove_folder")
    }

    pub fn open_approved_root(&self, display: &str) -> Result<(), String> {
        let saved: Option<String> = self
            .db
            .query_row(
                "SELECT path FROM approved_roots WHERE path = ?1",
                [display],
                |row| row.get(0),
            )
            .optional()
            .map_err(db_error)?;
        let saved = saved.ok_or("Choose a read-only folder in SANA settings first.")?;
        let root = reopen_root(&saved)?;
        self.audit("open_approved_folder")?;
        open_in_explorer(&root)
    }

    pub fn settings(&self) -> Result<LocalSettings, String> {
        let retention_days = self
            .db
            .query_row(
                "SELECT value FROM settings WHERE key = 'retention_days'",
                [],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        Ok(LocalSettings { retention_days })
    }

    pub fn set_retention_days(&mut self, retention_days: u32) -> Result<(), String> {
        if !(1..=3650).contains(&retention_days) {
            return Err("Choose a retention period from 1 to 3650 days.".into());
        }
        self.db
            .execute(
                "UPDATE settings SET value = ?1 WHERE key = 'retention_days'",
                [retention_days],
            )
            .map_err(db_error)?;
        self.prune()?;
        self.audit("set_retention")
    }

    /// The caller must confirm deletion independently of voice or model text.
    pub fn clear_category(&mut self, category: &str) -> Result<(), String> {
        let statement = match category {
            "notes" => "DELETE FROM notes",
            "reminders" => "DELETE FROM reminders",
            "audit" => "DELETE FROM audit",
            "approved_folders" => "DELETE FROM approved_roots",
            "conversation" => "DELETE FROM conversation",
            _ => return Err("Unknown local data category.".into()),
        };
        self.db.execute(statement, []).map_err(db_error)?;
        Ok(())
    }

    pub fn export_json(&self) -> Result<String, String> {
        let mut notes = self
            .db
            .prepare("SELECT id, text, created_at FROM notes ORDER BY id")
            .map_err(db_error)?;
        let mut reminders = self
            .db
            .prepare("SELECT id, text, due_at, delivered FROM reminders ORDER BY id")
            .map_err(db_error)?;
        let mut audit = self
            .db
            .prepare("SELECT action, created_at FROM audit ORDER BY rowid")
            .map_err(db_error)?;
        let mut conversation = self
            .db
            .prepare("SELECT user, assistant, created_at FROM conversation ORDER BY id")
            .map_err(db_error)?;
        let notes = notes.query_map([], |row| {
            Ok(serde_json::json!({"id": row.get::<_, i64>(0)?, "text": row.get::<_, String>(1)?, "created_at": row.get::<_, i64>(2)?}))
        }).map_err(db_error)?.collect::<Result<Vec<_>, _>>().map_err(db_error)?;
        let reminders = reminders.query_map([], |row| {
            Ok(serde_json::json!({"id": row.get::<_, i64>(0)?, "text": row.get::<_, String>(1)?, "due_at": row.get::<_, i64>(2)?, "delivered": row.get::<_, bool>(3)?}))
        }).map_err(db_error)?.collect::<Result<Vec<_>, _>>().map_err(db_error)?;
        let audit = audit.query_map([], |row| {
            Ok(serde_json::json!({"action": row.get::<_, String>(0)?, "created_at": row.get::<_, i64>(1)?}))
        }).map_err(db_error)?.collect::<Result<Vec<_>, _>>().map_err(db_error)?;
        let conversation = conversation
            .query_map([], |row| {
                Ok(serde_json::json!({
                    "user": row.get::<_, String>(0)?,
                    "assistant": row.get::<_, String>(1)?,
                    "created_at": row.get::<_, i64>(2)?,
                }))
            })
            .map_err(db_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_error)?;
        serde_json::to_string_pretty(&serde_json::json!({
            "version": 1,
            "settings": self.settings()?,
            "approved_folders": self.roots()?,
            "notes": notes, "reminders": reminders, "audit": audit, "conversation": conversation,
        }))
        .map_err(|_| "SANA could not export local records.".into())
    }

    /// Explicitly approved online exchanges only. Keep context bounded and ordered.
    pub fn history_for_online(&self) -> Result<Vec<(String, String)>, String> {
        self.prune()?;
        let mut statement = self
            .db
            .prepare(
                "SELECT user, assistant FROM
             (SELECT id, user, assistant FROM conversation ORDER BY id DESC LIMIT 4)
             ORDER BY id",
            )
            .map_err(db_error)?;
        let rows = statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(db_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_error)
    }

    pub fn save_exchange(&mut self, user: &str, assistant: &str) -> Result<(), String> {
        if user.trim().is_empty() || assistant.trim().is_empty() {
            return Err("A completed conversation exchange is required.".into());
        }
        let user: String = user.chars().take(MAX_TEXT).collect();
        let assistant: String = assistant.chars().take(2_000).collect();
        self.db
            .execute(
                "INSERT INTO conversation(user, assistant, created_at) VALUES (?1, ?2, ?3)",
                params![user, assistant, Utc::now().timestamp()],
            )
            .map_err(db_error)?;
        self.prune()
    }

    pub fn due_reminders(&self) -> Result<Vec<Reminder>, String> {
        let mut statement = self
            .db
            .prepare(
                "SELECT id, text, due_at FROM reminders
             WHERE delivered = 0 AND due_at <= ?1 ORDER BY due_at, id LIMIT 5",
            )
            .map_err(db_error)?;
        let rows = statement
            .query_map([Utc::now().timestamp()], |row| {
                Ok(Reminder {
                    id: row.get(0)?,
                    text: row.get(1)?,
                    due_at: row.get(2)?,
                })
            })
            .map_err(db_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_error)
    }

    pub fn acknowledge_reminder(&mut self, id: i64) -> Result<(), String> {
        self.db
            .execute("UPDATE reminders SET delivered = 1 WHERE id = ?1", [id])
            .map_err(db_error)?;
        Ok(())
    }

    pub fn route(&mut self, transcript: &str) -> Result<Option<String>, String> {
        let transcript = transcript.trim();
        if transcript.is_empty() {
            return Ok(None);
        }
        if transcript.chars().take(1025).count() > 1024 || transcript.chars().any(char::is_control)
        {
            return Ok(Some(
                "Say a short command or question and try again.".into(),
            ));
        }
        let Some(intent) = parse(transcript) else {
            return Ok(None);
        };
        self.audit(intent.action())?;
        let answer = match intent {
            Intent::Time => format!("It's {}.", LocalClock::now().format("%-I:%M %p")),
            Intent::Date => format!("Today is {}.", LocalClock::now().format("%A, %B %-d, %Y")),
            Intent::Calculate(expression) => calculate(expression),
            Intent::Launch(app) => launch(app)?,
            Intent::OpenFolder => self.open_folder()?,
            Intent::Search(name) => self.search(name)?,
            Intent::AddNote(note) => self.add_note(note)?,
            Intent::ReadNote => self.read_note()?,
            Intent::AddReminder(text) => self.add_reminder(text)?,
            Intent::ReadReminders => self.read_reminders()?,
            Intent::Diagnostics => format!(
                "Local storage is ready. {} approved read-only folders. Retention is {} days.",
                self.roots()?.len(),
                self.settings()?.retention_days,
            ),
        };
        Ok(Some(answer))
    }

    fn add_note(&mut self, note: &str) -> Result<String, String> {
        let note = bounded_text(note)?;
        self.db
            .execute(
                "INSERT INTO notes(text, created_at) VALUES (?1, ?2)",
                params![note, Utc::now().timestamp()],
            )
            .map_err(db_error)?;
        Ok("I saved your note on this device.".into())
    }

    fn read_note(&self) -> Result<String, String> {
        self.prune()?;
        let last = self
            .db
            .query_row(
                "SELECT text FROM notes ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error)?;
        Ok(last.unwrap_or_else(|| "You have no saved notes.".into()))
    }

    fn add_reminder(&mut self, instruction: &str) -> Result<String, String> {
        let Some((amount, units, body)) = reminder_parts(instruction) else {
            return Ok("Say, for example, remind me in five minutes to stretch.".into());
        };
        let body = bounded_text(body)?;
        let due_at = Utc::now().timestamp() + amount * units;
        self.db
            .execute(
                "INSERT INTO reminders(text, due_at) VALUES (?1, ?2)",
                params![body, due_at],
            )
            .map_err(db_error)?;
        Ok("I saved your reminder on this device.".into())
    }

    fn read_reminders(&self) -> Result<String, String> {
        let mut statement = self.db.prepare(
            "SELECT text, due_at FROM reminders WHERE delivered = 0 ORDER BY due_at, id LIMIT 5",
        ).map_err(db_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(db_error)?;
        let mut reminders = Vec::new();
        for row in rows {
            let (text, due) = row.map_err(db_error)?;
            if let Some(due) = DateTime::<Utc>::from_timestamp(due, 0) {
                reminders.push(format!(
                    "{}. {}",
                    due.with_timezone(&LocalClock).format("%b %-d at %-I:%M %p"),
                    text
                ));
            }
        }
        Ok(if reminders.is_empty() {
            "You have no pending reminders.".into()
        } else {
            reminders.join(". ")
        })
    }

    fn open_folder(&self) -> Result<String, String> {
        let roots = self.roots()?;
        let [root] = roots.as_slice() else {
            return Ok(if roots.is_empty() {
                "Choose a read-only folder in SANA settings first."
            } else {
                "More than one folder is approved. Open the folder you want from SANA settings."
            }
            .into());
        };
        self.open_approved_root(root)?;
        Ok("I opened your approved folder.".into())
    }

    fn search(&self, query: &str) -> Result<String, String> {
        let name = bounded_text(query)?.to_lowercase();
        if name.contains(['/', '\\', ':']) || name == "." || name == ".." || name.starts_with('.') {
            return Ok("Say the file name only. SANA searches your approved folders.".into());
        }
        let scopes = self.roots()?;
        if scopes.is_empty() {
            return Ok("Choose a read-only folder in SANA settings first.".into());
        }
        let mut search = FileSearch::new(&name);
        for scope in scopes {
            if search.full() {
                break;
            }
            if let Ok(root) = reopen_root(&scope) {
                search.scan(&root, &root, 0);
            }
        }
        Ok(if search.matches.is_empty() {
            if search.full() {
                "The search limit was reached before finding a matching file."
            } else {
                "I did not find a matching file in your approved folders."
            }
            .into()
        } else {
            format!(
                "I found {}. {}",
                search.matches.join(", "),
                if search.full() {
                    "Search stopped at its limit."
                } else {
                    ""
                },
            )
            .trim_end()
            .into()
        })
    }

    fn prune(&self) -> Result<(), String> {
        let cutoff = Utc::now().timestamp() - i64::from(self.settings()?.retention_days) * 86_400;
        self.db
            .execute("DELETE FROM notes WHERE created_at < ?1", [cutoff])
            .map_err(db_error)?;
        self.db
            .execute(
                "DELETE FROM reminders WHERE delivered = 1 AND due_at < ?1",
                [cutoff],
            )
            .map_err(db_error)?;
        self.db
            .execute("DELETE FROM audit WHERE created_at < ?1", [cutoff])
            .map_err(db_error)?;
        self.db
            .execute("DELETE FROM conversation WHERE created_at < ?1", [cutoff])
            .map_err(db_error)?;
        Ok(())
    }

    fn audit(&self, action: &str) -> Result<(), String> {
        self.db
            .execute(
                "INSERT INTO audit(action, created_at) VALUES (?1, ?2)",
                params![action, Utc::now().timestamp()],
            )
            .map_err(db_error)?;
        Ok(())
    }
}

fn db_error(_: rusqlite::Error) -> String {
    "SANA could not access its local records.".into()
}

fn bounded_text(value: &str) -> Result<&str, String> {
    let value = value.trim();
    if value.is_empty()
        || value.chars().take(MAX_TEXT + 1).count() > MAX_TEXT
        || value.chars().any(char::is_control)
    {
        return Err("Say a short command or note and try again.".into());
    }
    Ok(value)
}

#[cfg(test)]
#[path = "local/tests.rs"]
mod tests;
