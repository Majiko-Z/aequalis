//! SQLite-backed operation ledger.
//!
//! Replaces the M1 JSONL file. One table is enough for now; the architecture
//! doc's `adjustments` table becomes relevant when rules and automation start
//! producing changes outside the UI.

use std::collections::HashMap;
use std::path::Path;

use aequalis_ipc::{LedgerEvent, Rule};
use rusqlite::{params, Connection, OptionalExtension};

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("sqlite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
}

/// The last applied value per action for a process; used for drift detection.
#[derive(Debug, Default, Clone)]
pub struct DesiredState {
    pub priority: Option<String>,
    pub affinity: Option<String>,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, StoreError> {
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let _ = conn.pragma_update(None, "synchronous", "NORMAL");
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS events (
                id          TEXT PRIMARY KEY,
                ts_ms       INTEGER NOT NULL,
                kind        TEXT NOT NULL,
                pid         INTEGER NOT NULL,
                start_time  INTEGER NOT NULL,
                image       TEXT NOT NULL,
                action      TEXT NOT NULL,
                before      TEXT,
                after       TEXT,
                source      TEXT NOT NULL,
                status      TEXT NOT NULL,
                message     TEXT NOT NULL,
                target_id   TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_events_ts ON events(ts_ms);
            CREATE INDEX IF NOT EXISTS idx_events_pid ON events(pid, start_time, ts_ms);
            CREATE TABLE IF NOT EXISTS rules (
                id            TEXT PRIMARY KEY,
                name          TEXT NOT NULL,
                enabled       INTEGER NOT NULL DEFAULT 1,
                match_kind    TEXT NOT NULL,
                match_pattern TEXT NOT NULL,
                priority      TEXT,
                affinity      TEXT,
                foreground_only INTEGER NOT NULL DEFAULT 0,
                power_source  TEXT NOT NULL DEFAULT 'any',
                max_instances INTEGER,
                created_at    INTEGER NOT NULL,
                hit_count     INTEGER NOT NULL DEFAULT 0,
                last_hit_ms   INTEGER
            );
            CREATE INDEX IF NOT EXISTS idx_rules_created ON rules(created_at);
            CREATE TABLE IF NOT EXISTS settings (
                key   TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            PRAGMA user_version = 4;
            "#,
        )?;
        // Forward migration for databases created before M5.
        let _ = conn.execute(
            "ALTER TABLE rules ADD COLUMN foreground_only INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "ALTER TABLE rules ADD COLUMN power_source TEXT NOT NULL DEFAULT 'any'",
            [],
        );
        let _ = conn.execute("ALTER TABLE rules ADD COLUMN max_instances INTEGER", []);
        Ok(Self { conn })
    }

    pub fn insert(&self, event: &LedgerEvent) -> Result<(), StoreError> {
        self.conn.execute(
            r#"INSERT INTO events
               (id, ts_ms, kind, pid, start_time, image, action, before, after, source, status, message, target_id)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)"#,
            params![
                event.id,
                event.ts_ms as i64,
                event.kind,
                event.pid as i64,
                event.start_time as i64,
                event.image,
                event.action,
                event.before.as_deref(),
                event.after.as_deref(),
                event.source,
                event.status,
                event.message,
                event.target_id.as_deref(),
            ],
        )?;
        Ok(())
    }

    pub fn recent(&self, limit: usize) -> Result<Vec<LedgerEvent>, StoreError> {
        let mut statement = self.conn.prepare(
            r#"SELECT id, ts_ms, kind, pid, start_time, image, action, before, after,
                      source, status, message, target_id
               FROM events ORDER BY ts_ms DESC, rowid DESC LIMIT ?1"#,
        )?;
        let rows = statement.query_map(params![limit as i64], row_to_event)?;
        let mut events = rows.collect::<Result<Vec<_>, _>>()?;
        events.reverse();
        Ok(events)
    }

    pub fn find(&self, id: &str) -> Result<Option<LedgerEvent>, StoreError> {
        let event = self
            .conn
            .query_row(
                r#"SELECT id, ts_ms, kind, pid, start_time, image, action, before, after,
                          source, status, message, target_id
                   FROM events WHERE id = ?1"#,
                params![id],
                row_to_event,
            )
            .optional()?;
        Ok(event)
    }

    pub fn last_active(&self) -> Result<Option<LedgerEvent>, StoreError> {
        let event = self
            .conn
            .query_row(
                r#"SELECT id, ts_ms, kind, pid, start_time, image, action, before, after,
                          source, status, message, target_id
                   FROM events
                   WHERE kind = 'adjust' AND status = 'applied'
                   ORDER BY ts_ms DESC, rowid DESC LIMIT 1"#,
                [],
                row_to_event,
            )
            .optional()?;
        Ok(event)
    }

    pub fn mark_undone(&self, id: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE events SET status = 'undone' WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    /// Latest applied value per action for every process, in one query.
    pub fn desired_all(&self) -> Result<HashMap<(u32, u64), DesiredState>, StoreError> {
        let mut statement = self.conn.prepare(
            r#"SELECT pid, start_time, action, after FROM events
               WHERE kind = 'adjust' AND status = 'applied'
                 AND action IN ('priority', 'affinity')
               ORDER BY ts_ms ASC, rowid ASC"#,
        )?;
        let mut rows = statement.query([])?;
        let mut desired: HashMap<(u32, u64), DesiredState> = HashMap::new();
        while let Some(row) = rows.next()? {
            let pid: i64 = row.get(0)?;
            let start: i64 = row.get(1)?;
            let action: String = row.get(2)?;
            let after: Option<String> = row.get(3)?;
            let entry = desired.entry((pid as u32, start as u64)).or_default();
            match action.as_str() {
                "priority" => entry.priority = after,
                "affinity" => entry.affinity = after,
                _ => {}
            }
        }
        Ok(desired)
    }
    pub fn list_rules(&self) -> Result<Vec<Rule>, StoreError> {
        let mut statement = self.conn.prepare(
            r#"SELECT id, name, enabled, match_kind, match_pattern, priority, affinity,
                      foreground_only, power_source, max_instances, created_at, hit_count, last_hit_ms
               FROM rules ORDER BY created_at ASC, id ASC"#,
        )?;
        let rows = statement.query_map([], row_to_rule)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    }

    pub fn get_rule(&self, id: &str) -> Result<Option<Rule>, StoreError> {
        Ok(self
            .conn
            .query_row(
                r#"SELECT id, name, enabled, match_kind, match_pattern, priority, affinity,
                          foreground_only, power_source, max_instances, created_at, hit_count, last_hit_ms
                   FROM rules WHERE id = ?1"#,
                params![id],
                row_to_rule,
            )
            .optional()?)
    }

    pub fn save_rule(&self, rule: &Rule) -> Result<(), StoreError> {
        self.conn.execute(
            r#"INSERT INTO rules
               (id, name, enabled, match_kind, match_pattern, priority, affinity,
                foreground_only, power_source, max_instances, created_at, hit_count, last_hit_ms)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
               ON CONFLICT(id) DO UPDATE SET
                   name = excluded.name,
                   enabled = excluded.enabled,
                   match_kind = excluded.match_kind,
                   match_pattern = excluded.match_pattern,
                   priority = excluded.priority,
                   affinity = excluded.affinity,
                   foreground_only = excluded.foreground_only,
                   power_source = excluded.power_source,
                   max_instances = excluded.max_instances"#,
            params![
                rule.id,
                rule.name,
                if rule.enabled { 1i64 } else { 0i64 },
                rule.match_kind,
                rule.match_pattern,
                rule.priority.as_deref(),
                rule.affinity.as_deref(),
                if rule.foreground_only { 1i64 } else { 0i64 },
                rule.power_source,
                rule.max_instances.map(|value| value as i64),
                rule.created_at as i64,
                rule.hit_count as i64,
                rule.last_hit_ms.map(|value| value as i64),
            ],
        )?;
        Ok(())
    }

    pub fn delete_rule(&self, id: &str) -> Result<(), StoreError> {
        self.conn
            .execute("DELETE FROM rules WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn set_rule_enabled(&self, id: &str, enabled: bool) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE rules SET enabled = ?2 WHERE id = ?1",
            params![id, if enabled { 1i64 } else { 0i64 }],
        )?;
        Ok(())
    }

    pub fn bump_rule_hit(&self, id: &str, ts_ms: u64) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE rules SET hit_count = hit_count + 1, last_hit_ms = ?2 WHERE id = ?1",
            params![id, ts_ms as i64],
        )?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

fn row_to_event(row: &rusqlite::Row<'_>) -> rusqlite::Result<LedgerEvent> {
    Ok(LedgerEvent {
        id: row.get(0)?,
        ts_ms: row.get::<_, i64>(1)? as u64,
        kind: row.get(2)?,
        pid: row.get::<_, i64>(3)? as u32,
        start_time: row.get::<_, i64>(4)? as u64,
        image: row.get(5)?,
        action: row.get(6)?,
        before: row.get(7)?,
        after: row.get(8)?,
        source: row.get(9)?,
        status: row.get(10)?,
        message: row.get(11)?,
        target_id: row.get(12)?,
    })
}

fn row_to_rule(row: &rusqlite::Row<'_>) -> rusqlite::Result<Rule> {
    Ok(Rule {
        id: row.get(0)?,
        name: row.get(1)?,
        enabled: row.get::<_, i64>(2)? != 0,
        match_kind: row.get(3)?,
        match_pattern: row.get(4)?,
        priority: row.get(5)?,
        affinity: row.get(6)?,
        foreground_only: row.get::<_, i64>(7)? != 0,
        power_source: row.get(8)?,
        max_instances: row.get::<_, Option<i64>>(9)?.map(|value| value as u32),
        created_at: row.get::<_, i64>(10)? as u64,
        hit_count: row.get::<_, i64>(11)? as u64,
        last_hit_ms: row.get::<_, Option<i64>>(12)?.map(|value| value as u64),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(id: &str, kind: &str, action: &str, after: &str) -> LedgerEvent {
        LedgerEvent {
            id: id.to_string(),
            ts_ms: 1,
            kind: kind.to_string(),
            pid: 42,
            start_time: 7,
            image: "x.exe".to_string(),
            action: action.to_string(),
            before: Some("normal".to_string()),
            after: Some(after.to_string()),
            source: "manual".to_string(),
            status: "applied".to_string(),
            message: String::new(),
            target_id: None,
        }
    }

    #[test]
    fn recent_is_chronological() {
        let store = Store::open_in_memory().unwrap();
        store
            .insert(&event("a", "adjust", "priority", "high"))
            .unwrap();
        store
            .insert(&event("b", "adjust", "affinity", "0xFF"))
            .unwrap();
        let recent = store.recent(10).unwrap();
        assert_eq!(
            recent.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    #[test]
    fn last_active_skips_undone() {
        let store = Store::open_in_memory().unwrap();
        store
            .insert(&event("a", "adjust", "priority", "high"))
            .unwrap();
        store
            .insert(&event("b", "adjust", "priority", "belowNormal"))
            .unwrap();
        assert_eq!(store.last_active().unwrap().unwrap().id, "b");
        store.mark_undone("b").unwrap();
        assert_eq!(store.last_active().unwrap().unwrap().id, "a");
    }

    #[test]
    fn rules_crud_and_hits() {
        let store = Store::open_in_memory().unwrap();
        let rule = Rule {
            id: "r1".into(),
            name: "game".into(),
            enabled: true,
            match_kind: "name".into(),
            match_pattern: "game*.exe".into(),
            priority: Some("high".into()),
            affinity: Some("0x55".into()),
            foreground_only: false,
            power_source: "any".into(),
            max_instances: None,
            created_at: 1,
            hit_count: 0,
            last_hit_ms: None,
        };
        store.save_rule(&rule).unwrap();
        assert_eq!(store.list_rules().unwrap().len(), 1);

        store.set_rule_enabled("r1", false).unwrap();
        assert!(!store.get_rule("r1").unwrap().unwrap().enabled);

        store.bump_rule_hit("r1", 123).unwrap();
        let updated = store.get_rule("r1").unwrap().unwrap();
        assert_eq!(updated.hit_count, 1);
        assert_eq!(updated.last_hit_ms, Some(123));

        store.delete_rule("r1").unwrap();
        assert!(store.list_rules().unwrap().is_empty());
    }
}
