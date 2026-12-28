use crate::error::{BevError, Result};
use crate::models::{
    DrivePlan, DrivePlanStatus, Playlist, SyncPlan, SyncPlanStatus, TrackRecord, VehicleTestRecord,
};
use crate::APP_NAME;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use std::fs;
use std::path::{Path, PathBuf};

/// Returns the default OS app data directory for BEV Audio.
pub fn default_app_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_NAME)
}

pub fn default_db_path() -> PathBuf {
    default_app_data_dir().join("bev.sqlite")
}

pub fn default_lock_dir() -> PathBuf {
    default_app_data_dir().join("locks")
}

pub struct Database {
    conn: Connection,
    pub path: PathBuf,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn,
            path: path.to_path_buf(),
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn,
            path: PathBuf::from(":memory:"),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS drive_plans (
                plan_id TEXT PRIMARY KEY,
                device_id TEXT NOT NULL,
                status TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS tracks (
                id TEXT PRIMARY KEY,
                path TEXT NOT NULL UNIQUE,
                sha256 TEXT NOT NULL,
                category TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                scanned_at TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_tracks_sha256 ON tracks(sha256);

            CREATE TABLE IF NOT EXISTS playlists (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                payload_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sync_bindings (
                plan_id TEXT PRIMARY KEY,
                identity TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS sync_plans (
                plan_id TEXT PRIMARY KEY,
                device_id TEXT NOT NULL,
                status TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sync_journal (
                device_id TEXT NOT NULL,
                dest_relative_path TEXT NOT NULL,
                sha256 TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                plan_id TEXT NOT NULL,
                verified_at TEXT NOT NULL,
                PRIMARY KEY (device_id, dest_relative_path)
            );

            CREATE TABLE IF NOT EXISTS vehicle_tests (
                id TEXT PRIMARY KEY,
                vehicle TEXT NOT NULL,
                firmware_version TEXT NOT NULL,
                test_code TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                recorded_at TEXT NOT NULL
            );
            "#,
        )?;
        Ok(())
    }

    // --- Drive plans ---

    pub fn save_drive_plan(&self, plan: &DrivePlan) -> Result<()> {
        let json = serde_json::to_string(plan)?;
        let status = serde_json::to_string(&plan.status)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            r#"
            INSERT INTO drive_plans (plan_id, device_id, status, payload_json, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(plan_id) DO UPDATE SET
                status = excluded.status,
                payload_json = excluded.payload_json,
                updated_at = excluded.updated_at
            "#,
            params![
                plan.plan_id,
                plan.device_id,
                status.trim_matches('"'),
                json,
                plan.created_at.to_rfc3339(),
                now
            ],
        )?;
        Ok(())
    }

    pub fn get_drive_plan(&self, plan_id: &str) -> Result<DrivePlan> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT json_set(payload_json, '$.status', status) FROM drive_plans WHERE plan_id = ?1",
                params![plan_id],
                |row| row.get(0),
            )
            .optional()?;
        match json {
            Some(s) => Ok(serde_json::from_str(&s)?),
            None => Err(BevError::PlanNotFound(plan_id.to_string())),
        }
    }

    pub fn set_drive_plan_status(&self, plan_id: &str, status: DrivePlanStatus) -> Result<()> {
        let mut plan = self.get_drive_plan(plan_id)?;
        plan.status = status;
        self.save_drive_plan(&plan)
    }

    pub fn invalidate_plans_for_device(&self, device_id: &str) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let tx = self.conn.unchecked_transaction()?;
        tx.execute(
            "UPDATE drive_plans SET status = 'invalidated', updated_at = ?1 WHERE device_id = ?2 AND status = 'planned'",
            params![now, device_id],
        )?;
        // Completed and interrupted plans can also be replayed for recovery.
        tx.execute(
            "UPDATE sync_plans SET status = 'invalidated', updated_at = ?1 WHERE device_id = ?2 AND status != 'invalidated'",
            params![now, device_id],
        )?;
        tx.commit()?;
        Ok(())
    }

    // --- Tracks ---

    pub fn upsert_track(&self, track: &TrackRecord) -> Result<()> {
        let json = serde_json::to_string(track)?;
        let cat = serde_json::to_string(&track.category)?;
        self.conn.execute(
            r#"
            INSERT INTO tracks (id, path, sha256, category, payload_json, scanned_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(path) DO UPDATE SET
                id = excluded.id,
                sha256 = excluded.sha256,
                category = excluded.category,
                payload_json = excluded.payload_json,
                scanned_at = excluded.scanned_at
            "#,
            params![
                track.id,
                track.path.to_string_lossy().to_string(),
                track.sha256,
                cat.trim_matches('"'),
                json,
                track.scanned_at.to_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn list_tracks(&self) -> Result<Vec<TrackRecord>> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload_json FROM tracks ORDER BY scanned_at DESC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row?)?);
        }
        Ok(out)
    }

    // --- Playlists ---

    pub fn save_playlist(&self, playlist: &Playlist) -> Result<()> {
        let json = serde_json::to_string(playlist)?;
        self.conn.execute(
            r#"
            INSERT INTO playlists (id, name, payload_json, updated_at)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(name) DO UPDATE SET
                id = excluded.id,
                payload_json = excluded.payload_json,
                updated_at = excluded.updated_at
            "#,
            params![
                playlist.id,
                playlist.name,
                json,
                playlist.updated_at.to_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn get_playlist_by_name(&self, name: &str) -> Result<Playlist> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT payload_json FROM playlists WHERE name = ?1",
                params![name],
                |row| row.get(0),
            )
            .optional()?;
        match json {
            Some(s) => Ok(serde_json::from_str(&s)?),
            None => Err(BevError::PlaylistNotFound(name.to_string())),
        }
    }

    pub fn list_playlists(&self) -> Result<Vec<Playlist>> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload_json FROM playlists ORDER BY name ASC")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row?)?);
        }
        Ok(out)
    }

    // --- Sync plans & journal ---

    pub fn save_sync_plan(&self, plan: &SyncPlan) -> Result<()> {
        let json = serde_json::to_string(plan)?;
        let status = serde_json::to_string(&plan.status)?;
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            r#"
            INSERT INTO sync_plans (plan_id, device_id, status, payload_json, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(plan_id) DO UPDATE SET
                status = excluded.status,
                payload_json = excluded.payload_json,
                updated_at = excluded.updated_at
            "#,
            params![
                plan.plan_id,
                plan.device_id,
                status.trim_matches('"'),
                json,
                plan.created_at.to_rfc3339(),
                now
            ],
        )?;
        Ok(())
    }

    pub fn bind_volume(&self, plan: &str, identity: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO sync_bindings VALUES (?1, ?2)",
            params![plan, identity],
        )?;
        Ok(())
    }
    pub fn volume_binding(&self, plan: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT identity FROM sync_bindings WHERE plan_id=?1",
                [plan],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn get_sync_plan(&self, plan_id: &str) -> Result<SyncPlan> {
        let json: Option<String> = self
            .conn
            .query_row(
                "SELECT json_set(payload_json, '$.status', status) FROM sync_plans WHERE plan_id = ?1",
                params![plan_id],
                |row| row.get(0),
            )
            .optional()?;
        match json {
            Some(s) => Ok(serde_json::from_str(&s)?),
            None => Err(BevError::PlanNotFound(plan_id.to_string())),
        }
    }

    pub fn set_sync_plan_status(&self, plan_id: &str, status: SyncPlanStatus) -> Result<()> {
        let mut plan = self.get_sync_plan(plan_id)?;
        plan.status = status;
        self.save_sync_plan(&plan)
    }

    pub fn record_journal_entry(
        &self,
        device_id: &str,
        dest_relative_path: &str,
        sha256: &str,
        size_bytes: u64,
        plan_id: &str,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        self.conn.execute(
            r#"
            INSERT INTO sync_journal (device_id, dest_relative_path, sha256, size_bytes, plan_id, verified_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(device_id, dest_relative_path) DO UPDATE SET
                sha256 = excluded.sha256,
                size_bytes = excluded.size_bytes,
                plan_id = excluded.plan_id,
                verified_at = excluded.verified_at
            "#,
            params![
                device_id,
                dest_relative_path,
                sha256,
                size_bytes as i64,
                plan_id,
                now
            ],
        )?;
        Ok(())
    }

    pub fn get_journal_entries(&self, device_id: &str) -> Result<Vec<(String, String, u64)>> {
        let mut stmt = self.conn.prepare(
            "SELECT dest_relative_path, sha256, size_bytes FROM sync_journal WHERE device_id = ?1 ORDER BY dest_relative_path ASC",
        )?;
        let rows = stmt.query_map(params![device_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)? as u64,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    // --- Vehicle test records ---

    pub fn record_vehicle_test(&self, record: &VehicleTestRecord) -> Result<()> {
        let json = serde_json::to_string(record)?;
        self.conn.execute(
            r#"
            INSERT INTO vehicle_tests (id, vehicle, firmware_version, test_code, payload_json, recorded_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
            params![
                record.id,
                record.vehicle,
                record.firmware_version,
                record.test_code,
                json,
                record.recorded_at.to_rfc3339()
            ],
        )?;
        Ok(())
    }

    pub fn list_vehicle_tests(&self, vehicle: Option<&str>) -> Result<Vec<VehicleTestRecord>> {
        let mut out = Vec::new();
        if let Some(v) = vehicle {
            let mut stmt = self.conn.prepare(
                "SELECT payload_json FROM vehicle_tests WHERE vehicle = ?1 ORDER BY recorded_at DESC",
            )?;
            let rows = stmt.query_map(params![v], |row| row.get::<_, String>(0))?;
            for row in rows {
                out.push(serde_json::from_str(&row?)?);
            }
        } else {
            let mut stmt = self
                .conn
                .prepare("SELECT payload_json FROM vehicle_tests ORDER BY recorded_at DESC")?;
            let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
            for row in rows {
                out.push(serde_json::from_str(&row?)?);
            }
        }
        Ok(out)
    }
}

impl Database {
    pub fn delete_playlist(&self, name: &str) -> Result<()> {
        self.get_playlist_by_name(name)?;
        self.conn
            .execute("DELETE FROM playlists WHERE name=?1", [name])?;
        Ok(())
    }
    pub fn save_queue(&self, name: &str, ids: &[String]) -> Result<Playlist> {
        if ids.is_empty() || name.trim().is_empty() {
            return Err(BevError::InspectionFailed(
                "Enter a playlist name and select tracks".into(),
            ));
        }
        let tracks = self.list_tracks()?;
        let mut entries = Vec::new();
        for id in ids {
            let t = tracks
                .iter()
                .find(|t| &t.id == id)
                .ok_or_else(|| BevError::InspectionFailed(format!("Unknown track {id}")))?;
            entries.push(crate::models::PlaylistEntry {
                position: entries.len() + 1,
                isrc: t.isrc.clone(),
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album.clone(),
                edition: t.edition.clone(),
                duration_secs: t.duration_secs,
                preferred_format: None,
                public_url: None,
                matched_track_id: Some(id.clone()),
                match_reason: Some("local selection".into()),
            });
        }
        let playlist = Playlist {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            source_kind: "local".into(),
            entries,
            updated_at: chrono::Utc::now(),
        };
        self.save_playlist(&playlist)?;
        Ok(playlist)
    }
}
