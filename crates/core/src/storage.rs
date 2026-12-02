use crate::error::{AppError, AppResult};
use crate::models::Task;
use crate::reminder::ComputedReminderJob;
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BackupAuditPair {
    pub id: String,
    pub name: String,
    pub zspace_dir: String,
    pub fnos_dir: String,
    #[serde(default = "default_audit_max_depth")]
    pub max_depth: u8,
}

fn default_audit_max_depth() -> u8 {
    3
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppSettings {
    pub todo_category_name: String,
    pub todo_category_id: Option<i64>,
    pub timezone: String,
    pub default_all_day_reminder_time: String,
    pub upcoming_days: u32,
    pub sync_interval_secs: u64,
    pub show_overdue_in_today: bool,
    pub close_to_tray: bool,
    pub autostart: bool,
    #[serde(default = "default_true")]
    pub default_auto_remind: bool,
    #[serde(default = "default_true")]
    pub notification_sound: bool,
    #[serde(default = "default_sticky_cat")]
    pub sticky_category_name: String,
    #[serde(default)]
    pub sticky_category_id: Option<i64>,
    #[serde(default)]
    pub nas_drop_dir: Option<String>,
    #[serde(default = "default_true")]
    pub bridge_nas_events: bool,
    #[serde(default = "default_connection_mode")]
    pub connection_mode: String,
    #[serde(default)]
    pub lan_host: Option<String>,
    #[serde(default)]
    pub allow_insecure_http: bool,
    #[serde(default = "default_cli_timeout")]
    pub cli_timeout_secs: u64,
    #[serde(default = "default_global_shortcut")]
    pub global_shortcut: String,
    #[serde(default = "default_credential_store")]
    pub credential_store: String,
    #[serde(default = "default_active_nas")]
    pub active_nas: String,
    #[serde(default = "default_fnos_profile")]
    pub fnos_profile: String,
    #[serde(default)]
    pub fnos_host: Option<String>,
    #[serde(default = "default_fnos_port")]
    pub fnos_port: u16,
    #[serde(default = "default_fnos_scheme")]
    pub fnos_scheme: String,
    #[serde(default)]
    pub fnos_allow_insecure_http: bool,
    #[serde(default)]
    pub fnos_tls_insecure: bool,
    #[serde(default)]
    pub fnos_drop_dir: Option<String>,
    #[serde(default)]
    pub zspace_read_only: bool,
    #[serde(default = "default_true")]
    pub fnos_read_only: bool,
    #[serde(default = "default_true")]
    pub patrol_enabled: bool,
    #[serde(default = "default_patrol_interval_hours")]
    pub patrol_interval_hours: u32,
    #[serde(default = "default_patrol_storage_warn_pct")]
    pub patrol_storage_warn_pct: u8,
    #[serde(default = "default_patrol_min_free_gb")]
    pub patrol_min_free_gb: u32,
    #[serde(default)]
    pub backup_audit_pairs: Vec<BackupAuditPair>,
    #[serde(default)]
    pub local_ai_endpoint: Option<String>,
    #[serde(default = "default_local_ai_model")]
    pub local_ai_model: String,
    #[serde(default)]
    pub local_ai_api_key: Option<String>,
}

fn default_local_ai_model() -> String {
    "qwen2.5:7b".into()
}

fn default_true() -> bool {
    true
}

fn default_sticky_cat() -> String {
    "ZSpace Sticky".into()
}

fn default_connection_mode() -> String {
    "auto".into()
}

fn default_cli_timeout() -> u64 {
    30
}

fn default_global_shortcut() -> String {
    "CommandOrControl+Shift+M".into()
}

fn default_credential_store() -> String {
    "file".into()
}

fn default_active_nas() -> String {
    "zspace".into()
}

fn default_fnos_profile() -> String {
    "home".into()
}

fn default_fnos_port() -> u16 {
    5666
}

fn default_fnos_scheme() -> String {
    "auto".into()
}

fn default_patrol_interval_hours() -> u32 {
    24
}

fn default_patrol_storage_warn_pct() -> u8 {
    85
}

fn default_patrol_min_free_gb() -> u32 {
    2048
}

impl AppSettings {
    pub fn normalized_and_validated(&self) -> AppResult<Self> {
        let mut next = self.clone();
        let mode = next.connection_mode.trim().to_ascii_lowercase();
        if !matches!(mode.as_str(), "auto" | "cloud" | "lan") {
            return Err(crate::error::AppError::Validation(format!(
                "不支持的连接模式：{mode}（仅支持 auto / cloud / lan）"
            )));
        }
        next.connection_mode = mode;

        next.lan_host = next
            .lan_host
            .take()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());

        if let Some(host) = &next.lan_host {
            if host.chars().any(|c| c.is_whitespace() || c.is_control()) {
                return Err(crate::error::AppError::Validation(
                    "内网 NAS 地址不能包含空格或控制字符".into(),
                ));
            }
            let lower = host.to_ascii_lowercase();
            let rest = if let Some(r) = lower.strip_prefix("https://") {
                r
            } else if let Some(r) = lower.strip_prefix("http://") {
                r
            } else {
                return Err(crate::error::AppError::Validation(
                    "内网 NAS 地址必须以 https:// 或 http:// 开头（例如 https://192.168.1.2:5056）"
                        .into(),
                ));
            };
            if rest.is_empty() || rest.starts_with('/') {
                return Err(crate::error::AppError::Validation(
                    "内网 NAS 地址缺少主机名或 IP".into(),
                ));
            }
            if next.connection_mode == "lan"
                && lower.starts_with("http://")
                && !next.allow_insecure_http
            {
                return Err(crate::error::AppError::Validation(
                    "使用 http:// 内网直连地址需勾选「允许不安全 HTTP 内网直连」，建议优先使用 https://"
                        .into(),
                ));
            }
        } else if next.connection_mode == "lan" {
            return Err(crate::error::AppError::Validation(
                "选择 LAN 内网直连模式时请填写 NAS 内网地址（如 https://192.168.1.2:5056）".into(),
            ));
        }

        let sc = next.global_shortcut.trim().to_string();
        if sc.is_empty() {
            next.global_shortcut = default_global_shortcut();
        } else {
            let has_mod = sc.split('+').any(|p| {
                matches!(
                    p.trim().to_ascii_lowercase().as_str(),
                    "commandorcontrol"
                        | "ctrl"
                        | "control"
                        | "cmd"
                        | "command"
                        | "super"
                        | "alt"
                        | "option"
                        | "shift"
                )
            });
            let parts: Vec<&str> = sc
                .split('+')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if parts.len() < 2
                || !has_mod
                || sc.chars().any(|c| c.is_control() || c.is_whitespace())
            {
                return Err(crate::error::AppError::Validation(
                    "全局呼出快捷键格式无效：需至少包含一个修饰键（如 CommandOrControl+Shift+M 或 Alt+Space）"
                        .into(),
                ));
            }
            next.global_shortcut = parts.join("+");
        }

        next.cli_timeout_secs = next.cli_timeout_secs.clamp(10, 600);
        let cs = next.credential_store.trim().to_ascii_lowercase();
        if !matches!(cs.as_str(), "file" | "auto" | "keyring") {
            return Err(crate::error::AppError::Validation(format!(
                "不支持的凭据存储策略：{cs}（仅支持 file / auto / keyring）"
            )));
        }
        next.credential_store = cs;

        let active_nas = next.active_nas.trim().to_ascii_lowercase();
        if !matches!(active_nas.as_str(), "zspace" | "fnos") {
            return Err(crate::error::AppError::Validation(format!(
                "不支持的 NAS 类型：{active_nas}（仅支持 zspace / fnos）"
            )));
        }
        next.active_nas = active_nas;

        let fnos_profile = next.fnos_profile.trim().to_string();
        if fnos_profile.is_empty() {
            next.fnos_profile = default_fnos_profile();
        } else if !fnos_profile
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            return Err(crate::error::AppError::Validation(
                "飞牛 Profile 名称仅支持 ASCII 字母、数字、_、-、.".into(),
            ));
        } else {
            next.fnos_profile = fnos_profile;
        }

        next.fnos_host = next
            .fnos_host
            .take()
            .map(|s| {
                let trimmed = s.trim().trim_end_matches('/');
                trimmed
                    .strip_prefix("https://")
                    .or_else(|| trimmed.strip_prefix("http://"))
                    .unwrap_or(trimmed)
                    .to_string()
            })
            .filter(|s| !s.is_empty());
        if let Some(h) = &next.fnos_host {
            if h.chars().any(|c| c.is_whitespace() || c.is_control()) || h.contains('/') {
                return Err(crate::error::AppError::Validation(
                    "飞牛主机地址仅填写 IP 或域名（例如 192.168.1.100 或 xxx.fnos.net）".into(),
                ));
            }
        }

        if next.fnos_port == 0 {
            next.fnos_port = default_fnos_port();
        }

        let fnos_scheme = next.fnos_scheme.trim().to_ascii_lowercase();
        if !matches!(fnos_scheme.as_str(), "auto" | "http" | "https") {
            return Err(crate::error::AppError::Validation(format!(
                "不支持的飞牛协议类型：{fnos_scheme}（仅支持 auto / http / https）"
            )));
        }
        next.fnos_scheme = fnos_scheme;

        next.fnos_drop_dir = next
            .fnos_drop_dir
            .take()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty());

        next.patrol_interval_hours = next.patrol_interval_hours.clamp(1, 168);
        next.patrol_storage_warn_pct = next.patrol_storage_warn_pct.clamp(50, 99);
        next.patrol_min_free_gb = next.patrol_min_free_gb.min(100_000);
        next.backup_audit_pairs = next
            .backup_audit_pairs
            .into_iter()
            .filter_map(|mut p| {
                p.id = p.id.trim().to_string();
                p.name = p.name.trim().to_string();
                p.zspace_dir = p.zspace_dir.trim().trim_end_matches('/').to_string();
                p.fnos_dir = p.fnos_dir.trim().trim_end_matches('/').to_string();
                p.max_depth = p.max_depth.clamp(1, 6);
                if p.zspace_dir.is_empty() || p.fnos_dir.is_empty() {
                    return None;
                }
                if p.name.is_empty() {
                    p.name = p.zspace_dir.clone();
                }
                Some(p)
            })
            .take(30)
            .collect();

        next.local_ai_endpoint = match next
            .local_ai_endpoint
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        {
            Some(ep) => Some(crate::asset_inventory::validate_local_ai_endpoint(&ep)?),
            None => None,
        };
        let model = next.local_ai_model.trim().to_string();
        next.local_ai_model = if model.is_empty() {
            default_local_ai_model()
        } else {
            model
        };
        next.local_ai_api_key = next
            .local_ai_api_key
            .take()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        Ok(next)
    }
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            todo_category_name: "ZSpace Memo".into(),
            todo_category_id: None,
            timezone: "Asia/Shanghai".into(),
            default_all_day_reminder_time: "09:00".into(),
            upcoming_days: 7,
            sync_interval_secs: 300,
            show_overdue_in_today: true,
            close_to_tray: true,
            autostart: true,
            default_auto_remind: true,
            notification_sound: true,
            sticky_category_name: default_sticky_cat(),
            sticky_category_id: None,
            nas_drop_dir: None,
            bridge_nas_events: true,
            connection_mode: default_connection_mode(),
            lan_host: None,
            allow_insecure_http: false,
            cli_timeout_secs: default_cli_timeout(),
            global_shortcut: default_global_shortcut(),
            credential_store: default_credential_store(),
            active_nas: default_active_nas(),
            fnos_profile: default_fnos_profile(),
            fnos_host: None,
            fnos_port: default_fnos_port(),
            fnos_scheme: default_fnos_scheme(),
            fnos_allow_insecure_http: false,
            fnos_tls_insecure: false,
            fnos_drop_dir: None,
            zspace_read_only: false,
            fnos_read_only: true,
            patrol_enabled: true,
            patrol_interval_hours: default_patrol_interval_hours(),
            patrol_storage_warn_pct: default_patrol_storage_warn_pct(),
            patrol_min_free_gb: default_patrol_min_free_gb(),
            backup_audit_pairs: Vec::new(),
            local_ai_endpoint: None,
            local_ai_model: default_local_ai_model(),
            local_ai_api_key: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuditLogEntry {
    pub id: i64,
    pub timestamp_utc: String,
    pub vendor: String,
    pub module: String,
    pub action: String,
    pub target: String,
    pub status: String, // "ok" | "blocked" | "error"
    pub duration_ms: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CachedTaskRow {
    pub id: i64,
    pub updated_at_unix: i64,
    pub length: i64,
    pub task: Task,
    pub last_valid_task_json: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationRecord {
    pub id: i64,
    pub job_key: String,
    pub task_id: i64,
    pub occurrence_key: String,
    pub title: String,
    pub body: String,
    pub fired_at_utc: String,
    pub late: bool,
    pub read: bool,
}

#[derive(Debug, Clone)]
pub struct DueReminderJob {
    pub job_key: String,
    pub task_id: i64,
    pub occurrence_key: String,
    pub reminder_id: String,
    pub fire_at_unix: i64,
    pub title: String,
    pub body: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowGeometryRecord {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dock_edge: Option<String>,
    #[serde(default)]
    pub visible: bool,
}

/// Local SQLite store (settings, rebuildable task index cache, reminder jobs, notifications).
pub struct LocalStorage {
    conn: Mutex<Connection>,
}

impl LocalStorage {
    pub fn open(path: &Path) -> AppResult<Self> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn lock_conn(&self) -> AppResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| AppError::Storage("本地数据库互斥锁异常".into()))
    }

    fn init_schema(&self) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA busy_timeout = 5000;
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS task_index (
                id INTEGER PRIMARY KEY,
                updated_at_unix INTEGER NOT NULL,
                length INTEGER NOT NULL,
                task_json TEXT NOT NULL,
                last_valid_task_json TEXT
            );
            CREATE TABLE IF NOT EXISTS reminder_jobs (
                job_key TEXT PRIMARY KEY,
                task_id INTEGER NOT NULL,
                occurrence_key TEXT NOT NULL,
                reminder_id TEXT NOT NULL,
                fire_at_unix INTEGER NOT NULL,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                kind TEXT NOT NULL DEFAULT 'rule',
                status TEXT NOT NULL DEFAULT 'pending',
                updated_at_unix INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_reminder_jobs_due
                ON reminder_jobs(status, fire_at_unix);
            CREATE TABLE IF NOT EXISTS notifications (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                job_key TEXT NOT NULL,
                task_id INTEGER NOT NULL,
                occurrence_key TEXT NOT NULL,
                title TEXT NOT NULL,
                body TEXT NOT NULL,
                fired_at_utc TEXT NOT NULL,
                late INTEGER NOT NULL DEFAULT 0,
                read INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS sticky_index (
                id INTEGER PRIMARY KEY,
                updated_at_unix INTEGER NOT NULL,
                length INTEGER NOT NULL,
                note_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS nas_seen_events (
                event_id TEXT PRIMARY KEY,
                seen_at_unix INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS audit_logs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                timestamp_utc TEXT NOT NULL,
                vendor TEXT NOT NULL,
                module TEXT NOT NULL,
                action TEXT NOT NULL,
                target TEXT NOT NULL,
                status TEXT NOT NULL,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                error TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_audit_logs_id_vendor
                ON audit_logs(vendor, id DESC);
            "#,
        )?;
        Ok(())
    }

    pub fn load_settings(&self) -> AppResult<AppSettings> {
        let conn = self.lock_conn()?;
        let val: Option<String> = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'app_settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        match val {
            Some(s) => Ok(serde_json::from_str(&s)?),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> AppResult<()> {
        let conn = self.lock_conn()?;
        let json = serde_json::to_string(settings)?;
        conn.execute(
            "INSERT INTO settings(key, value) VALUES('app_settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![json],
        )?;
        Ok(())
    }

    pub fn get_cached_task(&self, id: i64) -> AppResult<Option<CachedTaskRow>> {
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT id, updated_at_unix, length, task_json, last_valid_task_json FROM task_index WHERE id = ?1",
                params![id],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .optional()?;
        match row {
            Some((id, updated_at_unix, length, task_json, last_valid_task_json)) => {
                let task: Task = serde_json::from_str(&task_json)?;
                Ok(Some(CachedTaskRow {
                    id,
                    updated_at_unix,
                    length,
                    task,
                    last_valid_task_json,
                }))
            }
            None => Ok(None),
        }
    }

    pub fn list_cached_tasks(&self) -> AppResult<Vec<Task>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare("SELECT task_json FROM task_index")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(serde_json::from_str(&r?)?);
        }
        Ok(out)
    }

    pub fn upsert_cached_task(
        &self,
        task: &Task,
        updated_at_unix: i64,
        length: i64,
        update_last_valid: bool,
    ) -> AppResult<()> {
        let conn = self.lock_conn()?;
        let task_json = serde_json::to_string(task)?;
        if update_last_valid {
            conn.execute(
                "INSERT INTO task_index(id, updated_at_unix, length, task_json, last_valid_task_json)
                 VALUES(?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT(id) DO UPDATE SET
                   updated_at_unix = excluded.updated_at_unix,
                   length = excluded.length,
                   task_json = excluded.task_json,
                   last_valid_task_json = excluded.last_valid_task_json",
                params![task.id, updated_at_unix, length, task_json],
            )?;
        } else {
            conn.execute(
                "INSERT INTO task_index(id, updated_at_unix, length, task_json, last_valid_task_json)
                 VALUES(?1, ?2, ?3, ?4, NULL)
                 ON CONFLICT(id) DO UPDATE SET
                   updated_at_unix = excluded.updated_at_unix,
                   length = excluded.length,
                   task_json = excluded.task_json",
                params![task.id, updated_at_unix, length, task_json],
            )?;
        }
        Ok(())
    }

    pub fn remove_cached_tasks_except(&self, keep_ids: &[i64]) -> AppResult<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now_unix = Utc::now().timestamp();
        if keep_ids.is_empty() {
            tx.execute("DELETE FROM task_index", [])?;
            tx.execute(
                "UPDATE reminder_jobs SET status = 'cancelled', updated_at_unix = ?1 WHERE status = 'pending'",
                params![now_unix],
            )?;
        } else {
            tx.execute_batch(
                "CREATE TEMP TABLE IF NOT EXISTS _zsm_keep_ids(id INTEGER PRIMARY KEY);
                 DELETE FROM _zsm_keep_ids;",
            )?;
            {
                let mut ins = tx.prepare("INSERT OR IGNORE INTO _zsm_keep_ids(id) VALUES(?1)")?;
                for id in keep_ids {
                    ins.execute(params![id])?;
                }
            }
            tx.execute(
                "DELETE FROM task_index WHERE id NOT IN (SELECT id FROM _zsm_keep_ids)",
                [],
            )?;
            tx.execute(
                "UPDATE reminder_jobs SET status = 'cancelled', updated_at_unix = ?1
                 WHERE status = 'pending' AND task_id NOT IN (SELECT id FROM _zsm_keep_ids)",
                params![now_unix],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_cached_task(&self, id: i64) -> AppResult<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now_unix = Utc::now().timestamp();
        tx.execute("DELETE FROM task_index WHERE id = ?1", params![id])?;
        tx.execute(
            "UPDATE reminder_jobs SET status = 'cancelled', updated_at_unix = ?1 WHERE task_id = ?2 AND status = 'pending'",
            params![now_unix, id],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Reconcile rule-based reminder jobs for a task (preserves already-sent jobs and snoozes).
    pub fn reconcile_task_jobs(&self, task_id: i64, jobs: &[ComputedReminderJob]) -> AppResult<()> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let now_unix = Utc::now().timestamp();

        if jobs.is_empty() {
            tx.execute(
                "UPDATE reminder_jobs SET status = 'cancelled', updated_at_unix = ?1
                 WHERE task_id = ?2 AND kind = 'rule' AND status = 'pending'",
                params![now_unix, task_id],
            )?;
        } else {
            tx.execute_batch(
                "CREATE TEMP TABLE IF NOT EXISTS _zsm_active_keys(job_key TEXT PRIMARY KEY);
                 DELETE FROM _zsm_active_keys;",
            )?;
            {
                let mut ins =
                    tx.prepare("INSERT OR IGNORE INTO _zsm_active_keys(job_key) VALUES(?1)")?;
                for j in jobs {
                    ins.execute(params![j.job_key])?;
                }
            }
            tx.execute(
                "UPDATE reminder_jobs SET status = 'cancelled', updated_at_unix = ?1
                 WHERE task_id = ?2 AND kind = 'rule' AND status = 'pending'
                   AND job_key NOT IN (SELECT job_key FROM _zsm_active_keys)",
                params![now_unix, task_id],
            )?;

            let mut upsert = tx.prepare(
                "INSERT INTO reminder_jobs(job_key, task_id, occurrence_key, reminder_id, fire_at_unix, title, body, kind, status, updated_at_unix)
                 VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 'rule', 'pending', ?8)
                 ON CONFLICT(job_key) DO UPDATE SET
                   title = excluded.title,
                   body = excluded.body,
                   updated_at_unix = excluded.updated_at_unix
                 WHERE reminder_jobs.status = 'pending'",
            )?;
            for j in jobs {
                upsert.execute(params![
                    j.job_key,
                    j.task_id,
                    j.occurrence_key,
                    j.reminder_id,
                    j.fire_at_utc.timestamp(),
                    j.title,
                    j.body,
                    now_unix
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn recover_stale_firing_jobs(&self, stale_before_unix: i64) -> AppResult<usize> {
        let conn = self.lock_conn()?;
        let now_unix = Utc::now().timestamp();
        let count = conn.execute(
            "UPDATE reminder_jobs SET status = 'pending', updated_at_unix = ?1
             WHERE status = 'firing' AND updated_at_unix <= ?2",
            params![now_unix, stale_before_unix],
        )?;
        Ok(count)
    }

    pub fn prune_old_records(&self, older_than_days: i64) -> AppResult<usize> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let cutoff = Utc::now().timestamp() - older_than_days.max(7) * 86_400;
        let mut removed = tx.execute(
            "DELETE FROM reminder_jobs WHERE status IN ('sent', 'cancelled') AND updated_at_unix < ?1",
            params![cutoff],
        )?;
        let cutoff_iso = DateTime::<Utc>::from_timestamp(cutoff, 0)
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_default();
        if !cutoff_iso.is_empty() {
            removed += tx.execute(
                "DELETE FROM notifications WHERE read = 1 AND fired_at_utc < ?1",
                params![cutoff_iso],
            )?;
        }
        // Keep at least the latest 500 seen NAS event IDs so initial baseline seeding is never reset.
        removed += tx.execute(
            "DELETE FROM nas_seen_events
             WHERE seen_at_unix < ?1
               AND event_id NOT IN (
                   SELECT event_id FROM nas_seen_events ORDER BY seen_at_unix DESC LIMIT 500
               )",
            params![cutoff],
        )?;
        tx.commit()?;
        Ok(removed)
    }

    pub fn add_snooze_job(
        &self,
        task_id: i64,
        occurrence_key: &str,
        fire_at_utc: DateTime<Utc>,
        title: &str,
        body: &str,
    ) -> AppResult<String> {
        let conn = self.lock_conn()?;
        let now_unix = Utc::now().timestamp();
        let job_key = format!(
            "snooze-{task_id}-{occurrence_key}-{}",
            fire_at_utc.timestamp()
        );
        conn.execute(
            "INSERT OR REPLACE INTO reminder_jobs(job_key, task_id, occurrence_key, reminder_id, fire_at_unix, title, body, kind, status, updated_at_unix)
             VALUES(?1, ?2, ?3, 'snooze', ?4, ?5, ?6, 'snooze', 'pending', ?7)",
            params![job_key, task_id, occurrence_key, fire_at_utc.timestamp(), title, body, now_unix],
        )?;
        Ok(job_key)
    }

    /// Atomically claim all pending jobs whose `fire_at_unix <= now_unix` (marks them `firing`).
    pub fn claim_due_jobs(&self, now_unix: i64) -> AppResult<Vec<DueReminderJob>> {
        let mut conn = self.lock_conn()?;
        let tx = conn.transaction()?;
        let jobs: Vec<DueReminderJob> = {
            let mut stmt = tx.prepare(
                "SELECT job_key, task_id, occurrence_key, reminder_id, fire_at_unix, title, body, kind
                 FROM reminder_jobs WHERE status = 'pending' AND fire_at_unix <= ?1
                 ORDER BY fire_at_unix ASC",
            )?;
            let rows = stmt.query_map(params![now_unix], |r| {
                Ok(DueReminderJob {
                    job_key: r.get(0)?,
                    task_id: r.get(1)?,
                    occurrence_key: r.get(2)?,
                    reminder_id: r.get(3)?,
                    fire_at_unix: r.get(4)?,
                    title: r.get(5)?,
                    body: r.get(6)?,
                    kind: r.get(7)?,
                })
            })?;
            let mut v = Vec::new();
            for row in rows {
                v.push(row?);
            }
            v
        };
        for j in &jobs {
            tx.execute(
                "UPDATE reminder_jobs SET status = 'firing', updated_at_unix = ?1 WHERE job_key = ?2",
                params![now_unix, j.job_key],
            )?;
        }
        tx.commit()?;
        Ok(jobs)
    }

    pub fn mark_job_status(&self, job_key: &str, status: &str) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE reminder_jobs SET status = ?1, updated_at_unix = ?2 WHERE job_key = ?3",
            params![status, Utc::now().timestamp(), job_key],
        )?;
        Ok(())
    }

    pub fn record_notification(
        &self,
        job_key: &str,
        task_id: i64,
        occurrence_key: &str,
        title: &str,
        body: &str,
        late: bool,
    ) -> AppResult<i64> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO notifications(job_key, task_id, occurrence_key, title, body, fired_at_utc, late, read)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 0)",
            params![
                job_key,
                task_id,
                occurrence_key,
                title,
                body,
                Utc::now().to_rfc3339(),
                if late { 1 } else { 0 }
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_notifications(&self, limit: u32) -> AppResult<Vec<NotificationRecord>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT id, job_key, task_id, occurrence_key, title, body, fired_at_utc, late, read
             FROM notifications ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(NotificationRecord {
                id: r.get(0)?,
                job_key: r.get(1)?,
                task_id: r.get(2)?,
                occurrence_key: r.get(3)?,
                title: r.get(4)?,
                body: r.get(5)?,
                fired_at_utc: r.get(6)?,
                late: r.get::<_, i64>(7)? != 0,
                read: r.get::<_, i64>(8)? != 0,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn mark_notification_read(&self, id: i64) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE notifications SET read = 1 WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn get_sticky(&self, id: i64) -> AppResult<Option<(i64, i64, String)>> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT updated_at_unix, length, note_json FROM sticky_index WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn list_stickies(&self) -> AppResult<Vec<String>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare("SELECT note_json FROM sticky_index")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn upsert_sticky(
        &self,
        id: i64,
        updated_at_unix: i64,
        length: i64,
        note_json: &str,
    ) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO sticky_index(id, updated_at_unix, length, note_json)
             VALUES(?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
               updated_at_unix = excluded.updated_at_unix,
               length = excluded.length,
               note_json = excluded.note_json",
            params![id, updated_at_unix, length, note_json],
        )?;
        Ok(())
    }

    pub fn delete_sticky(&self, id: i64) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM sticky_index WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn has_any_seen_nas_events(&self) -> AppResult<bool> {
        let conn = self.lock_conn()?;
        let cnt: i64 = conn.query_row("SELECT COUNT(*) FROM nas_seen_events", [], |r| r.get(0))?;
        Ok(cnt > 0)
    }

    pub fn is_nas_event_seen(&self, event_id: &str) -> AppResult<bool> {
        let conn = self.lock_conn()?;
        let found: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM nas_seen_events WHERE event_id = ?1",
                params![event_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn mark_nas_event_seen(&self, event_id: &str) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR IGNORE INTO nas_seen_events(event_id, seen_at_unix) VALUES(?1, ?2)",
            params![event_id, Utc::now().timestamp()],
        )?;
        Ok(())
    }

    pub fn get_kv(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT value FROM settings WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn set_kv(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO settings(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn delete_kv(&self, key: &str) -> AppResult<()> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM settings WHERE key = ?1", params![key])?;
        Ok(())
    }

    pub fn load_window_geometry(&self, label: &str) -> AppResult<Option<WindowGeometryRecord>> {
        let Some(raw) = self.get_kv(&format!("win_geom:{label}"))? else {
            return Ok(None);
        };
        Ok(serde_json::from_str(&raw).ok())
    }

    pub fn save_window_geometry(&self, label: &str, geom: &WindowGeometryRecord) -> AppResult<()> {
        let json = serde_json::to_string(geom)?;
        self.set_kv(&format!("win_geom:{label}"), &json)
    }

    pub fn delete_window_geometry(&self, label: &str) -> AppResult<()> {
        self.delete_kv(&format!("win_geom:{label}"))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn insert_audit_log(
        &self,
        vendor: &str,
        module: &str,
        action: &str,
        target: &str,
        status: &str,
        duration_ms: u64,
        error: Option<&str>,
    ) -> AppResult<i64> {
        let conn = self.lock_conn()?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO audit_logs(timestamp_utc, vendor, module, action, target, status, duration_ms, error)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                now,
                vendor,
                module,
                action,
                target,
                status,
                duration_ms as i64,
                error
            ],
        )?;
        let id = conn.last_insert_rowid();
        // Keep latest 1000 audit entries so local SQLite never grows unbounded.
        let _ = conn.execute(
            "DELETE FROM audit_logs WHERE id NOT IN (SELECT id FROM audit_logs ORDER BY id DESC LIMIT 1000)",
            [],
        );
        Ok(id)
    }

    pub fn list_audit_logs(
        &self,
        limit: u32,
        vendor: Option<&str>,
    ) -> AppResult<Vec<AuditLogEntry>> {
        let conn = self.lock_conn()?;
        let capped = limit.clamp(1, 500) as i64;
        let vendor_filter = vendor
            .map(str::trim)
            .filter(|s| matches!(*s, "zspace" | "fnos"));

        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<AuditLogEntry> {
            Ok(AuditLogEntry {
                id: r.get(0)?,
                timestamp_utc: r.get(1)?,
                vendor: r.get(2)?,
                module: r.get(3)?,
                action: r.get(4)?,
                target: r.get(5)?,
                status: r.get(6)?,
                duration_ms: r.get(7)?,
                error: r.get(8)?,
            })
        };

        let mut rows = Vec::new();
        if let Some(v) = vendor_filter {
            let mut stmt = conn.prepare(
                "SELECT id, timestamp_utc, vendor, module, action, target, status, duration_ms, error
                 FROM audit_logs WHERE vendor = ?1 ORDER BY id DESC LIMIT ?2",
            )?;
            let iter = stmt.query_map(params![v, capped], map_row)?;
            for item in iter {
                rows.push(item?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT id, timestamp_utc, vendor, module, action, target, status, duration_ms, error
                 FROM audit_logs ORDER BY id DESC LIMIT ?1",
            )?;
            let iter = stmt.query_map(params![capped], map_row)?;
            for item in iter {
                rows.push(item?);
            }
        }
        Ok(rows)
    }

    pub fn clear_audit_logs(&self) -> AppResult<u64> {
        let conn = self.lock_conn()?;
        let deleted = conn.execute("DELETE FROM audit_logs", [])?;
        Ok(deleted as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_geometry_persistence_round_trips_and_deletes() {
        let store = LocalStorage::open_in_memory().unwrap();
        assert_eq!(store.load_window_geometry("floating").unwrap(), None);

        let rec = WindowGeometryRecord {
            x: 1080,
            y: 120,
            width: 360,
            height: 540,
            dock_edge: Some("right".to_string()),
            visible: true,
        };
        store.save_window_geometry("floating", &rec).unwrap();
        assert_eq!(store.load_window_geometry("floating").unwrap(), Some(rec));

        store.delete_window_geometry("floating").unwrap();
        assert_eq!(store.load_window_geometry("floating").unwrap(), None);
    }

    #[test]
    fn audit_logs_insert_filter_and_clear() {
        let store = LocalStorage::open_in_memory().unwrap();
        store
            .insert_audit_log("zspace", "docker", "restart", "emby", "ok", 420, None)
            .unwrap();
        store
            .insert_audit_log(
                "fnos",
                "files",
                "upload",
                "/vol1/downloads/a.txt",
                "blocked",
                1,
                Some("只读模式已拦截"),
            )
            .unwrap();

        let all = store.list_audit_logs(50, None).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].vendor, "fnos");
        assert_eq!(all[0].status, "blocked");

        let only_zs = store.list_audit_logs(50, Some("zspace")).unwrap();
        assert_eq!(only_zs.len(), 1);
        assert_eq!(only_zs[0].target, "emby");

        assert_eq!(store.clear_audit_logs().unwrap(), 2);
        assert!(store.list_audit_logs(50, None).unwrap().is_empty());
    }

    #[test]
    fn legacy_settings_migrate_with_connection_defaults_and_validate_lan() {
        let legacy_json = r#"{
            "todo_category_name": "ZSpace Memo",
            "todo_category_id": 2,
            "timezone": "Asia/Shanghai",
            "default_all_day_reminder_time": "09:00",
            "upcoming_days": 7,
            "sync_interval_secs": 300,
            "show_overdue_in_today": true,
            "close_to_tray": true,
            "autostart": true
        }"#;
        let parsed: AppSettings = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(parsed.connection_mode, "auto");
        assert_eq!(parsed.lan_host, None);
        assert!(!parsed.allow_insecure_http);
        assert_eq!(parsed.cli_timeout_secs, 30);
        assert!(!parsed.zspace_read_only);
        assert!(parsed.fnos_read_only);
        assert!(parsed.patrol_enabled);
        assert_eq!(parsed.patrol_storage_warn_pct, 85);
        assert_eq!(parsed.patrol_min_free_gb, 2048);

        let mut bad_http = parsed.clone();
        bad_http.connection_mode = "LAN".into();
        bad_http.lan_host = Some("http://192.168.1.2:5055/".into());
        assert!(bad_http.normalized_and_validated().is_err());

        bad_http.allow_insecure_http = true;
        bad_http.cli_timeout_secs = 2;
        let ok = bad_http.normalized_and_validated().unwrap();
        assert_eq!(ok.connection_mode, "lan");
        assert_eq!(ok.lan_host.as_deref(), Some("http://192.168.1.2:5055"));
        assert_eq!(ok.cli_timeout_secs, 10);

        let mut missing_host = parsed.clone();
        missing_host.connection_mode = "lan".into();
        assert!(missing_host.normalized_and_validated().is_err());

        let mut bad_scheme = parsed;
        bad_scheme.connection_mode = "lan".into();
        bad_scheme.lan_host = Some("192.168.1.2:5055".into());
        assert!(bad_scheme.normalized_and_validated().is_err());
    }
}
