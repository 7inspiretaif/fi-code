use crate::config::{
    builtin_profiles, AgentMode, ConfigOverride, ExportedConfiguration, GlobalSettings,
    ModelConfig, ModelProfile, PermissionLevel,
};
use crate::error::{AppError, AppResult};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectRecord {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub project_type: Option<String>,
    pub default_profile_id: Option<String>,
    pub custom_system_prompt: Option<String>,
    pub last_opened_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversationRecord {
    pub id: String,
    pub project_id: Option<String>,
    pub title: String,
    pub model: Option<String>,
    pub mode: AgentMode,
    pub permission_level: PermissionLevel,
    pub config_overrides: ConfigOverride,
    pub summary: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageRecord {
    pub id: String,
    pub conversation_id: String,
    pub role: String,
    pub content: String,
    pub thinking: Option<String>,
    pub tool_calls_json: Option<String>,
    pub tool_call_id: Option<String>,
    pub tool_name: Option<String>,
    pub attachments_json: Option<String>,
    pub metadata_json: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolLogRecord {
    pub id: String,
    pub conversation_id: String,
    pub message_id: Option<String>,
    pub tool_name: String,
    pub arguments_json: String,
    pub result_json: String,
    pub success: bool,
    pub duration_ms: i64,
    pub approved_by: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskPlanStep {
    pub id: String,
    pub title: String,
    pub status: String, // pending | in_progress | completed | failed | skipped
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskPlanRecord {
    pub id: String,
    pub conversation_id: String,
    pub title: String,
    pub steps: Vec<TaskPlanStep>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginStateRecord {
    pub plugin_id: String,
    pub scope: String, // "global" or project_id
    pub enabled: bool,
    pub install_path: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwarmSessionRecord {
    pub id: String,
    pub conversation_id: Option<String>,
    pub project_id: Option<String>,
    pub goal: String,
    pub coordinator_model: String,
    pub status: String, // "planning" | "running" | "paused" | "completed" | "cancelled" | "failed"
    pub max_concurrency: usize,
    pub summary: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwarmWorkerRecord {
    pub id: String,
    pub session_id: String,
    pub name: String,
    pub role: String, // "researcher" | "coder" | "reviewer" | "custom"
    pub model: String,
    pub task_prompt: String,
    pub workspace_mode: String, // "shared_readonly" | "isolated_worktree" | "isolated_staging"
    pub work_dir: String,
    pub branch_name: Option<String>,
    pub status: String, // "queued" | "running" | "paused" | "completed" | "failed" | "cancelled" | "merged" | "discarded"
    pub result_summary: Option<String>,
    pub diff_preview: Option<String>,
    pub merged: bool,
    pub error: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SwarmMessageRecord {
    pub id: String,
    pub session_id: String,
    pub sender: String,
    pub recipient: Option<String>,
    pub content: String,
    pub kind: String, // "brief" | "update" | "finding" | "review" | "user" | "system"
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointRecord {
    pub id: String,
    pub conversation_id: String,
    pub message_id: Option<String>,
    pub label: String,
    pub file_count: usize,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointFileRecord {
    pub id: String,
    pub checkpoint_id: String,
    pub rel_path: String,
    pub existed: bool,
    pub original_content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeChunkRecord {
    pub id: String,
    pub project_id: String,
    pub rel_path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub content: String,
    pub file_hash: String,
    pub embedding: Option<Vec<f32>>,
    pub model_name: Option<String>,
    pub updated_at: String,
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
}

impl Database {
    pub fn open_default() -> AppResult<Self> {
        let base_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("fi-code");
        std::fs::create_dir_all(&base_dir)?;
        let db_path = base_dir.join("fi_code.db");
        Self::open_path(&db_path)
    }

    pub fn open_path(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    pub fn open_in_memory() -> AppResult<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
        };
        db.init_schema()?;
        Ok(db)
    }

    fn lock(&self) -> AppResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| AppError::Other("Database mutex poisoned".to_string()))
    }

    fn init_schema(&self) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                root_path TEXT NOT NULL UNIQUE,
                project_type TEXT,
                default_profile_id TEXT,
                custom_system_prompt TEXT,
                last_opened_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS conversations (
                id TEXT PRIMARY KEY,
                project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
                title TEXT NOT NULL,
                model TEXT,
                mode TEXT NOT NULL DEFAULT 'agent',
                permission_level TEXT NOT NULL DEFAULT 'standard_autonomy',
                config_overrides_json TEXT NOT NULL DEFAULT '{}',
                summary TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS messages (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                thinking TEXT,
                tool_calls_json TEXT,
                tool_call_id TEXT,
                tool_name TEXT,
                attachments_json TEXT,
                metadata_json TEXT,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_messages_conv ON messages(conversation_id, created_at);

            CREATE TABLE IF NOT EXISTS tool_logs (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                message_id TEXT,
                tool_name TEXT NOT NULL,
                arguments_json TEXT NOT NULL,
                result_json TEXT NOT NULL,
                success INTEGER NOT NULL,
                duration_ms INTEGER NOT NULL,
                approved_by TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_tool_logs_conv ON tool_logs(conversation_id, created_at);

            CREATE TABLE IF NOT EXISTS task_plans (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL UNIQUE REFERENCES conversations(id) ON DELETE CASCADE,
                title TEXT NOT NULL,
                steps_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS global_settings (
                key TEXT PRIMARY KEY,
                value_json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS model_profiles (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL UNIQUE,
                description TEXT NOT NULL,
                is_builtin INTEGER NOT NULL DEFAULT 0,
                is_default INTEGER NOT NULL DEFAULT 0,
                generation_params_json TEXT NOT NULL,
                resource_params_json TEXT NOT NULL,
                system_prompt_suffix TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS model_configs (
                model_name TEXT PRIMARY KEY,
                profile_id TEXT,
                custom_system_prompt TEXT,
                generation_params_json TEXT NOT NULL,
                resource_params_json TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS plugin_states (
                plugin_id TEXT NOT NULL,
                scope TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                install_path TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                PRIMARY KEY (plugin_id, scope)
            );

            CREATE TABLE IF NOT EXISTS swarm_sessions (
                id TEXT PRIMARY KEY,
                conversation_id TEXT REFERENCES conversations(id) ON DELETE SET NULL,
                project_id TEXT REFERENCES projects(id) ON DELETE SET NULL,
                goal TEXT NOT NULL,
                coordinator_model TEXT NOT NULL,
                status TEXT NOT NULL,
                max_concurrency INTEGER NOT NULL DEFAULT 2,
                summary TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS swarm_workers (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL REFERENCES swarm_sessions(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                role TEXT NOT NULL,
                model TEXT NOT NULL,
                task_prompt TEXT NOT NULL,
                workspace_mode TEXT NOT NULL,
                work_dir TEXT NOT NULL,
                branch_name TEXT,
                status TEXT NOT NULL,
                result_summary TEXT,
                diff_preview TEXT,
                merged INTEGER NOT NULL DEFAULT 0,
                error TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_swarm_workers_session ON swarm_workers(session_id, created_at);

            CREATE TABLE IF NOT EXISTS swarm_messages (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL REFERENCES swarm_sessions(id) ON DELETE CASCADE,
                sender TEXT NOT NULL,
                recipient TEXT,
                content TEXT NOT NULL,
                kind TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_swarm_messages_session ON swarm_messages(session_id, created_at);

            CREATE TABLE IF NOT EXISTS checkpoints (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                message_id TEXT,
                label TEXT NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_checkpoints_conv ON checkpoints(conversation_id, created_at DESC);

            CREATE TABLE IF NOT EXISTS checkpoint_files (
                id TEXT PRIMARY KEY,
                checkpoint_id TEXT NOT NULL REFERENCES checkpoints(id) ON DELETE CASCADE,
                rel_path TEXT NOT NULL,
                existed INTEGER NOT NULL,
                original_content TEXT,
                UNIQUE(checkpoint_id, rel_path)
            );

            CREATE TABLE IF NOT EXISTS code_chunks (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL,
                rel_path TEXT NOT NULL,
                start_line INTEGER NOT NULL,
                end_line INTEGER NOT NULL,
                content TEXT NOT NULL,
                file_hash TEXT NOT NULL,
                embedding BLOB,
                model_name TEXT,
                updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_code_chunks_proj ON code_chunks(project_id, rel_path);
            "#,
        )?;
        drop(conn);
        self.seed_defaults()?;
        Ok(())
    }

    fn seed_defaults(&self) -> AppResult<()> {
        let now = Utc::now().to_rfc3339();
        let conn = self.lock()?;

        // Seed global settings if absent
        let existing: Option<String> = conn
            .query_row(
                "SELECT value_json FROM global_settings WHERE key = 'settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;

        if existing.is_none() {
            let json = serde_json::to_string(&GlobalSettings::default())?;
            conn.execute(
                "INSERT INTO global_settings (key, value_json) VALUES ('settings', ?1)",
                params![json],
            )?;
        }

        // Seed built-in profiles if absent
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM model_profiles WHERE is_builtin = 1",
            [],
            |r| r.get(0),
        )?;

        if count == 0 {
            for p in builtin_profiles(&now) {
                conn.execute(
                    "INSERT OR IGNORE INTO model_profiles
                     (id, name, description, is_builtin, is_default, generation_params_json, resource_params_json, system_prompt_suffix, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        p.id,
                        p.name,
                        p.description,
                        if p.is_builtin { 1 } else { 0 },
                        if p.is_default { 1 } else { 0 },
                        serde_json::to_string(&p.generation_params)?,
                        serde_json::to_string(&p.resource_params)?,
                        p.system_prompt_suffix,
                        p.created_at,
                        p.updated_at,
                    ],
                )?;
            }
        }

        Ok(())
    }

    // ---- Global Settings ----

    pub fn get_global_settings(&self) -> AppResult<GlobalSettings> {
        let conn = self.lock()?;
        let val: Option<String> = conn
            .query_row(
                "SELECT value_json FROM global_settings WHERE key = 'settings'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        match val {
            Some(s) => Ok(serde_json::from_str(&s)?),
            None => Ok(GlobalSettings::default()),
        }
    }

    pub fn save_global_settings(&self, settings: &GlobalSettings) -> AppResult<()> {
        let conn = self.lock()?;
        let json = serde_json::to_string(settings)?;
        conn.execute(
            "INSERT INTO global_settings (key, value_json) VALUES ('settings', ?1)
             ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json",
            params![json],
        )?;
        Ok(())
    }

    // ---- Model Profiles ----

    pub fn list_profiles(&self) -> AppResult<Vec<ModelProfile>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, description, is_builtin, is_default, generation_params_json, resource_params_json, system_prompt_suffix, created_at, updated_at
             FROM model_profiles ORDER BY is_builtin DESC, name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let gen_s: String = row.get(5)?;
            let res_s: String = row.get(6)?;
            Ok(ModelProfile {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                is_builtin: row.get::<_, i64>(3)? != 0,
                is_default: row.get::<_, i64>(4)? != 0,
                generation_params: serde_json::from_str(&gen_s).unwrap_or_default(),
                resource_params: serde_json::from_str(&res_s).unwrap_or_default(),
                system_prompt_suffix: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn save_profile(&self, profile: &ModelProfile) -> AppResult<ModelProfile> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        let mut p = profile.clone();
        if p.id.trim().is_empty() {
            p.id = Uuid::new_v4().to_string();
        }
        if p.created_at.trim().is_empty() {
            p.created_at = now.clone();
        }
        p.updated_at = now;

        if p.is_default {
            conn.execute("UPDATE model_profiles SET is_default = 0", [])?;
        }

        conn.execute(
            "INSERT INTO model_profiles
             (id, name, description, is_builtin, is_default, generation_params_json, resource_params_json, system_prompt_suffix, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               description = excluded.description,
               is_default = excluded.is_default,
               generation_params_json = excluded.generation_params_json,
               resource_params_json = excluded.resource_params_json,
               system_prompt_suffix = excluded.system_prompt_suffix,
               updated_at = excluded.updated_at",
            params![
                p.id,
                p.name,
                p.description,
                if p.is_builtin { 1 } else { 0 },
                if p.is_default { 1 } else { 0 },
                serde_json::to_string(&p.generation_params)?,
                serde_json::to_string(&p.resource_params)?,
                p.system_prompt_suffix,
                p.created_at,
                p.updated_at,
            ],
        )?;
        Ok(p)
    }

    pub fn set_default_profile(&self, profile_id: &str) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute("UPDATE model_profiles SET is_default = 0", [])?;
        conn.execute(
            "UPDATE model_profiles SET is_default = 1 WHERE id = ?1",
            params![profile_id],
        )?;
        drop(conn);

        let mut gs = self.get_global_settings()?;
        gs.default_profile_id = Some(profile_id.to_string());
        self.save_global_settings(&gs)?;
        Ok(())
    }

    pub fn delete_profile(&self, profile_id: &str) -> AppResult<()> {
        let conn = self.lock()?;
        let is_builtin: Option<i64> = conn
            .query_row(
                "SELECT is_builtin FROM model_profiles WHERE id = ?1",
                params![profile_id],
                |r| r.get(0),
            )
            .optional()?;
        if is_builtin == Some(1) {
            return Err(AppError::Validation(
                "Built-in profiles cannot be deleted; duplicate and customize instead.".to_string(),
            ));
        }
        conn.execute("DELETE FROM model_profiles WHERE id = ?1", params![profile_id])?;
        Ok(())
    }

    // ---- Model Configs ----

    pub fn get_model_config(&self, model_name: &str) -> AppResult<Option<ModelConfig>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT model_name, profile_id, custom_system_prompt, generation_params_json, resource_params_json, updated_at
                 FROM model_configs WHERE model_name = ?1",
                params![model_name],
                |row| {
                    let gen_s: String = row.get(3)?;
                    let res_s: String = row.get(4)?;
                    Ok(ModelConfig {
                        model_name: row.get(0)?,
                        profile_id: row.get(1)?,
                        custom_system_prompt: row.get(2)?,
                        generation_params: serde_json::from_str(&gen_s).unwrap_or_default(),
                        resource_params: serde_json::from_str(&res_s).unwrap_or_default(),
                        updated_at: row.get(5)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_model_configs(&self) -> AppResult<Vec<ModelConfig>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT model_name, profile_id, custom_system_prompt, generation_params_json, resource_params_json, updated_at
             FROM model_configs ORDER BY model_name ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            let gen_s: String = row.get(3)?;
            let res_s: String = row.get(4)?;
            Ok(ModelConfig {
                model_name: row.get(0)?,
                profile_id: row.get(1)?,
                custom_system_prompt: row.get(2)?,
                generation_params: serde_json::from_str(&gen_s).unwrap_or_default(),
                resource_params: serde_json::from_str(&res_s).unwrap_or_default(),
                updated_at: row.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn save_model_config(&self, cfg: &ModelConfig) -> AppResult<ModelConfig> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        let mut c = cfg.clone();
        c.updated_at = now;
        conn.execute(
            "INSERT INTO model_configs
             (model_name, profile_id, custom_system_prompt, generation_params_json, resource_params_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(model_name) DO UPDATE SET
               profile_id = excluded.profile_id,
               custom_system_prompt = excluded.custom_system_prompt,
               generation_params_json = excluded.generation_params_json,
               resource_params_json = excluded.resource_params_json,
               updated_at = excluded.updated_at",
            params![
                c.model_name,
                c.profile_id,
                c.custom_system_prompt,
                serde_json::to_string(&c.generation_params)?,
                serde_json::to_string(&c.resource_params)?,
                c.updated_at,
            ],
        )?;
        Ok(c)
    }

    // ---- Export / Import ----

    pub fn export_configuration(&self) -> AppResult<ExportedConfiguration> {
        Ok(ExportedConfiguration {
            version: "1.0".to_string(),
            exported_at: Utc::now().to_rfc3339(),
            global_settings: self.get_global_settings()?,
            profiles: self.list_profiles()?,
            model_configs: self.list_model_configs()?,
        })
    }

    pub fn import_configuration(&self, bundle: &ExportedConfiguration) -> AppResult<()> {
        self.save_global_settings(&bundle.global_settings)?;
        for profile in &bundle.profiles {
            self.save_profile(profile)?;
        }
        for cfg in &bundle.model_configs {
            self.save_model_config(cfg)?;
        }
        Ok(())
    }

    // ---- Projects ----

    pub fn upsert_project(
        &self,
        root_path: &str,
        project_type: Option<String>,
    ) -> AppResult<ProjectRecord> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        let name = Path::new(root_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Workspace")
            .to_string();

        let existing: Option<ProjectRecord> = conn
            .query_row(
                "SELECT id, name, root_path, project_type, default_profile_id, custom_system_prompt, last_opened_at
                 FROM projects WHERE root_path = ?1",
                params![root_path],
                |row| {
                    Ok(ProjectRecord {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        root_path: row.get(2)?,
                        project_type: row.get(3)?,
                        default_profile_id: row.get(4)?,
                        custom_system_prompt: row.get(5)?,
                        last_opened_at: row.get(6)?,
                    })
                },
            )
            .optional()?;

        if let Some(mut proj) = existing {
            proj.last_opened_at = now.clone();
            if project_type.is_some() {
                proj.project_type = project_type.clone();
            }
            conn.execute(
                "UPDATE projects SET last_opened_at = ?1, project_type = COALESCE(?2, project_type) WHERE id = ?3",
                params![now, project_type, proj.id],
            )?;
            return Ok(proj);
        }

        let proj = ProjectRecord {
            id: Uuid::new_v4().to_string(),
            name,
            root_path: root_path.to_string(),
            project_type,
            default_profile_id: None,
            custom_system_prompt: None,
            last_opened_at: now,
        };
        conn.execute(
            "INSERT INTO projects (id, name, root_path, project_type, default_profile_id, custom_system_prompt, last_opened_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                proj.id,
                proj.name,
                proj.root_path,
                proj.project_type,
                proj.default_profile_id,
                proj.custom_system_prompt,
                proj.last_opened_at
            ],
        )?;
        Ok(proj)
    }

    pub fn list_recent_projects(&self, limit: usize) -> AppResult<Vec<ProjectRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, name, root_path, project_type, default_profile_id, custom_system_prompt, last_opened_at
             FROM projects ORDER BY last_opened_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |row| {
            Ok(ProjectRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                root_path: row.get(2)?,
                project_type: row.get(3)?,
                default_profile_id: row.get(4)?,
                custom_system_prompt: row.get(5)?,
                last_opened_at: row.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_project(&self, project_id: &str) -> AppResult<Option<ProjectRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT id, name, root_path, project_type, default_profile_id, custom_system_prompt, last_opened_at
                 FROM projects WHERE id = ?1",
                params![project_id],
                |row| {
                    Ok(ProjectRecord {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        root_path: row.get(2)?,
                        project_type: row.get(3)?,
                        default_profile_id: row.get(4)?,
                        custom_system_prompt: row.get(5)?,
                        last_opened_at: row.get(6)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn update_project_settings(
        &self,
        project_id: &str,
        default_profile_id: Option<String>,
        custom_system_prompt: Option<String>,
    ) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE projects SET default_profile_id = ?1, custom_system_prompt = ?2 WHERE id = ?3",
            params![default_profile_id, custom_system_prompt, project_id],
        )?;
        Ok(())
    }

    // ---- Conversations ----

    pub fn create_conversation(
        &self,
        project_id: Option<String>,
        title: Option<String>,
        model: Option<String>,
        mode: AgentMode,
        permission_level: PermissionLevel,
    ) -> AppResult<ConversationRecord> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        let conv = ConversationRecord {
            id: Uuid::new_v4().to_string(),
            project_id,
            title: title.unwrap_or_else(|| "New Conversation".to_string()),
            model,
            mode,
            permission_level,
            config_overrides: ConfigOverride::default(),
            summary: None,
            created_at: now.clone(),
            updated_at: now,
        };
        conn.execute(
            "INSERT INTO conversations
             (id, project_id, title, model, mode, permission_level, config_overrides_json, summary, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                conv.id,
                conv.project_id,
                conv.title,
                conv.model,
                conv.mode.as_str(),
                conv.permission_level.as_str(),
                serde_json::to_string(&conv.config_overrides)?,
                conv.summary,
                conv.created_at,
                conv.updated_at
            ],
        )?;
        Ok(conv)
    }

    pub fn list_conversations(&self, project_id: Option<&str>) -> AppResult<Vec<ConversationRecord>> {
        let conn = self.lock()?;
        let query = if project_id.is_some() {
            "SELECT id, project_id, title, model, mode, permission_level, config_overrides_json, summary, created_at, updated_at
             FROM conversations WHERE project_id = ?1 ORDER BY updated_at DESC"
        } else {
            "SELECT id, project_id, title, model, mode, permission_level, config_overrides_json, summary, created_at, updated_at
             FROM conversations ORDER BY updated_at DESC"
        };
        let mut stmt = conn.prepare(query)?;
        let mapper = |row: &rusqlite::Row<'_>| {
            let mode_s: String = row.get(4)?;
            let perm_s: String = row.get(5)?;
            let ov_s: String = row.get(6)?;
            Ok(ConversationRecord {
                id: row.get(0)?,
                project_id: row.get(1)?,
                title: row.get(2)?,
                model: row.get(3)?,
                mode: AgentMode::from_str(&mode_s),
                permission_level: PermissionLevel::from_str(&perm_s),
                config_overrides: serde_json::from_str(&ov_s).unwrap_or_default(),
                summary: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            })
        };
        let rows = if let Some(pid) = project_id {
            stmt.query_map(params![pid], mapper)?
        } else {
            stmt.query_map([], mapper)?
        };
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_conversation(&self, id: &str) -> AppResult<Option<ConversationRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT id, project_id, title, model, mode, permission_level, config_overrides_json, summary, created_at, updated_at
                 FROM conversations WHERE id = ?1",
                params![id],
                |row| {
                    let mode_s: String = row.get(4)?;
                    let perm_s: String = row.get(5)?;
                    let ov_s: String = row.get(6)?;
                    Ok(ConversationRecord {
                        id: row.get(0)?,
                        project_id: row.get(1)?,
                        title: row.get(2)?,
                        model: row.get(3)?,
                        mode: AgentMode::from_str(&mode_s),
                        permission_level: PermissionLevel::from_str(&perm_s),
                        config_overrides: serde_json::from_str(&ov_s).unwrap_or_default(),
                        summary: row.get(7)?,
                        created_at: row.get(8)?,
                        updated_at: row.get(9)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn update_conversation_meta(
        &self,
        id: &str,
        title: Option<String>,
        model: Option<Option<String>>,
        mode: Option<AgentMode>,
        permission_level: Option<PermissionLevel>,
        config_overrides: Option<ConfigOverride>,
        summary: Option<Option<String>>,
    ) -> AppResult<()> {
        let mut conv = self
            .get_conversation(id)?
            .ok_or_else(|| AppError::NotFound(format!("Conversation {id}")))?;
        if let Some(t) = title {
            conv.title = t;
        }
        if let Some(m) = model {
            conv.model = m;
        }
        if let Some(md) = mode {
            conv.mode = md;
        }
        if let Some(pl) = permission_level {
            conv.permission_level = pl;
        }
        if let Some(ov) = config_overrides {
            conv.config_overrides = ov;
        }
        if let Some(sm) = summary {
            conv.summary = sm;
        }
        conv.updated_at = Utc::now().to_rfc3339();

        let conn = self.lock()?;
        conn.execute(
            "UPDATE conversations
             SET title = ?1, model = ?2, mode = ?3, permission_level = ?4, config_overrides_json = ?5, summary = ?6, updated_at = ?7
             WHERE id = ?8",
            params![
                conv.title,
                conv.model,
                conv.mode.as_str(),
                conv.permission_level.as_str(),
                serde_json::to_string(&conv.config_overrides)?,
                conv.summary,
                conv.updated_at,
                conv.id
            ],
        )?;
        Ok(())
    }

    pub fn delete_conversation(&self, id: &str) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM conversations WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ---- Messages ----

    pub fn add_message(&self, msg: &MessageRecord) -> AppResult<MessageRecord> {
        let conn = self.lock()?;
        let mut m = msg.clone();
        if m.id.trim().is_empty() {
            m.id = Uuid::new_v4().to_string();
        }
        if m.created_at.trim().is_empty() {
            m.created_at = Utc::now().to_rfc3339();
        }
        conn.execute(
            "INSERT INTO messages
             (id, conversation_id, role, content, thinking, tool_calls_json, tool_call_id, tool_name, attachments_json, metadata_json, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                m.id,
                m.conversation_id,
                m.role,
                m.content,
                m.thinking,
                m.tool_calls_json,
                m.tool_call_id,
                m.tool_name,
                m.attachments_json,
                m.metadata_json,
                m.created_at
            ],
        )?;
        conn.execute(
            "UPDATE conversations SET updated_at = ?1 WHERE id = ?2",
            params![m.created_at, m.conversation_id],
        )?;
        Ok(m)
    }

    pub fn list_messages(&self, conversation_id: &str) -> AppResult<Vec<MessageRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, conversation_id, role, content, thinking, tool_calls_json, tool_call_id, tool_name, attachments_json, metadata_json, created_at
             FROM messages WHERE conversation_id = ?1 ORDER BY created_at ASC, rowid ASC",
        )?;
        let rows = stmt.query_map(params![conversation_id], |row| {
            Ok(MessageRecord {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                role: row.get(2)?,
                content: row.get(3)?,
                thinking: row.get(4)?,
                tool_calls_json: row.get(5)?,
                tool_call_id: row.get(6)?,
                tool_name: row.get(7)?,
                attachments_json: row.get(8)?,
                metadata_json: row.get(9)?,
                created_at: row.get(10)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---- Tool Logs ----

    pub fn add_tool_log(&self, log: &ToolLogRecord) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO tool_logs
             (id, conversation_id, message_id, tool_name, arguments_json, result_json, success, duration_ms, approved_by, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                log.id,
                log.conversation_id,
                log.message_id,
                log.tool_name,
                log.arguments_json,
                log.result_json,
                if log.success { 1 } else { 0 },
                log.duration_ms,
                log.approved_by,
                log.created_at
            ],
        )?;
        Ok(())
    }

    pub fn list_tool_logs(&self, conversation_id: &str) -> AppResult<Vec<ToolLogRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, conversation_id, message_id, tool_name, arguments_json, result_json, success, duration_ms, approved_by, created_at
             FROM tool_logs WHERE conversation_id = ?1 ORDER BY created_at DESC, rowid DESC",
        )?;
        let rows = stmt.query_map(params![conversation_id], |row| {
            Ok(ToolLogRecord {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                message_id: row.get(2)?,
                tool_name: row.get(3)?,
                arguments_json: row.get(4)?,
                result_json: row.get(5)?,
                success: row.get::<_, i64>(6)? != 0,
                duration_ms: row.get(7)?,
                approved_by: row.get(8)?,
                created_at: row.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---- Task Plans ----

    pub fn upsert_task_plan(&self, plan: &TaskPlanRecord) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO task_plans (id, conversation_id, title, steps_json, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(conversation_id) DO UPDATE SET
               title = excluded.title,
               steps_json = excluded.steps_json,
               updated_at = excluded.updated_at",
            params![
                plan.id,
                plan.conversation_id,
                plan.title,
                serde_json::to_string(&plan.steps)?,
                plan.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn get_task_plan(&self, conversation_id: &str) -> AppResult<Option<TaskPlanRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT id, conversation_id, title, steps_json, updated_at FROM task_plans WHERE conversation_id = ?1",
                params![conversation_id],
                |row| {
                    let steps_s: String = row.get(3)?;
                    Ok(TaskPlanRecord {
                        id: row.get(0)?,
                        conversation_id: row.get(1)?,
                        title: row.get(2)?,
                        steps: serde_json::from_str(&steps_s).unwrap_or_default(),
                        updated_at: row.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    // ---- Plugin States ----

    pub fn get_plugin_state(&self, plugin_id: &str, scope: &str) -> AppResult<Option<PluginStateRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT plugin_id, scope, enabled, install_path, updated_at
                 FROM plugin_states WHERE plugin_id = ?1 AND scope = ?2",
                params![plugin_id, scope],
                |row| {
                    Ok(PluginStateRecord {
                        plugin_id: row.get(0)?,
                        scope: row.get(1)?,
                        enabled: row.get::<_, i64>(2)? != 0,
                        install_path: row.get(3)?,
                        updated_at: row.get(4)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_plugin_states(&self) -> AppResult<Vec<PluginStateRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT plugin_id, scope, enabled, install_path, updated_at FROM plugin_states",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(PluginStateRecord {
                plugin_id: row.get(0)?,
                scope: row.get(1)?,
                enabled: row.get::<_, i64>(2)? != 0,
                install_path: row.get(3)?,
                updated_at: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn set_plugin_state(
        &self,
        plugin_id: &str,
        scope: &str,
        enabled: bool,
        install_path: &str,
    ) -> AppResult<PluginStateRecord> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO plugin_states (plugin_id, scope, enabled, install_path, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(plugin_id, scope) DO UPDATE SET
               enabled = excluded.enabled,
               install_path = excluded.install_path,
               updated_at = excluded.updated_at",
            params![plugin_id, scope, if enabled { 1 } else { 0 }, install_path, now],
        )?;
        Ok(PluginStateRecord {
            plugin_id: plugin_id.to_string(),
            scope: scope.to_string(),
            enabled,
            install_path: install_path.to_string(),
            updated_at: now,
        })
    }

    pub fn delete_plugin_states(&self, plugin_id: &str) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM plugin_states WHERE plugin_id = ?1",
            params![plugin_id],
        )?;
        Ok(())
    }

    // ---- Swarm Sessions, Workers, Messages ----

    pub fn create_swarm_session(&self, session: &SwarmSessionRecord) -> AppResult<SwarmSessionRecord> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO swarm_sessions
             (id, conversation_id, project_id, goal, coordinator_model, status, max_concurrency, summary, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                session.id,
                session.conversation_id,
                session.project_id,
                session.goal,
                session.coordinator_model,
                session.status,
                session.max_concurrency as i64,
                session.summary,
                session.created_at,
                session.updated_at
            ],
        )?;
        Ok(session.clone())
    }

    pub fn update_swarm_session_status(
        &self,
        session_id: &str,
        status: &str,
        summary: Option<String>,
    ) -> AppResult<()> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE swarm_sessions SET status = ?1, summary = COALESCE(?2, summary), updated_at = ?3 WHERE id = ?4",
            params![status, summary, now, session_id],
        )?;
        Ok(())
    }

    pub fn get_swarm_session(&self, session_id: &str) -> AppResult<Option<SwarmSessionRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT id, conversation_id, project_id, goal, coordinator_model, status, max_concurrency, summary, created_at, updated_at
                 FROM swarm_sessions WHERE id = ?1",
                params![session_id],
                |row| {
                    Ok(SwarmSessionRecord {
                        id: row.get(0)?,
                        conversation_id: row.get(1)?,
                        project_id: row.get(2)?,
                        goal: row.get(3)?,
                        coordinator_model: row.get(4)?,
                        status: row.get(5)?,
                        max_concurrency: row.get::<_, i64>(6)?.max(1) as usize,
                        summary: row.get(7)?,
                        created_at: row.get(8)?,
                        updated_at: row.get(9)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_swarm_sessions(&self, project_id: Option<&str>) -> AppResult<Vec<SwarmSessionRecord>> {
        let conn = self.lock()?;
        let query = if project_id.is_some() {
            "SELECT id, conversation_id, project_id, goal, coordinator_model, status, max_concurrency, summary, created_at, updated_at
             FROM swarm_sessions WHERE project_id = ?1 ORDER BY updated_at DESC LIMIT 30"
        } else {
            "SELECT id, conversation_id, project_id, goal, coordinator_model, status, max_concurrency, summary, created_at, updated_at
             FROM swarm_sessions ORDER BY updated_at DESC LIMIT 30"
        };
        let mut stmt = conn.prepare(query)?;
        let mapper = |row: &rusqlite::Row<'_>| {
            Ok(SwarmSessionRecord {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                project_id: row.get(2)?,
                goal: row.get(3)?,
                coordinator_model: row.get(4)?,
                status: row.get(5)?,
                max_concurrency: row.get::<_, i64>(6)?.max(1) as usize,
                summary: row.get(7)?,
                created_at: row.get(8)?,
                updated_at: row.get(9)?,
            })
        };
        let rows = if let Some(pid) = project_id {
            stmt.query_map(params![pid], mapper)?
        } else {
            stmt.query_map([], mapper)?
        };
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn upsert_swarm_worker(&self, w: &SwarmWorkerRecord) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO swarm_workers
             (id, session_id, name, role, model, task_prompt, workspace_mode, work_dir, branch_name, status, result_summary, diff_preview, merged, error, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
             ON CONFLICT(id) DO UPDATE SET
               status = excluded.status,
               work_dir = excluded.work_dir,
               branch_name = excluded.branch_name,
               result_summary = excluded.result_summary,
               diff_preview = excluded.diff_preview,
               merged = excluded.merged,
               error = excluded.error,
               updated_at = excluded.updated_at",
            params![
                w.id,
                w.session_id,
                w.name,
                w.role,
                w.model,
                w.task_prompt,
                w.workspace_mode,
                w.work_dir,
                w.branch_name,
                w.status,
                w.result_summary,
                w.diff_preview,
                if w.merged { 1 } else { 0 },
                w.error,
                w.created_at,
                w.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn get_swarm_worker(&self, worker_id: &str) -> AppResult<Option<SwarmWorkerRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT id, session_id, name, role, model, task_prompt, workspace_mode, work_dir, branch_name, status, result_summary, diff_preview, merged, error, created_at, updated_at
                 FROM swarm_workers WHERE id = ?1",
                params![worker_id],
                |row| {
                    Ok(SwarmWorkerRecord {
                        id: row.get(0)?,
                        session_id: row.get(1)?,
                        name: row.get(2)?,
                        role: row.get(3)?,
                        model: row.get(4)?,
                        task_prompt: row.get(5)?,
                        workspace_mode: row.get(6)?,
                        work_dir: row.get(7)?,
                        branch_name: row.get(8)?,
                        status: row.get(9)?,
                        result_summary: row.get(10)?,
                        diff_preview: row.get(11)?,
                        merged: row.get::<_, i64>(12)? != 0,
                        error: row.get(13)?,
                        created_at: row.get(14)?,
                        updated_at: row.get(15)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_swarm_workers(&self, session_id: &str) -> AppResult<Vec<SwarmWorkerRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, session_id, name, role, model, task_prompt, workspace_mode, work_dir, branch_name, status, result_summary, diff_preview, merged, error, created_at, updated_at
             FROM swarm_workers WHERE session_id = ?1 ORDER BY created_at ASC, rowid ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |row| {
            Ok(SwarmWorkerRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                name: row.get(2)?,
                role: row.get(3)?,
                model: row.get(4)?,
                task_prompt: row.get(5)?,
                workspace_mode: row.get(6)?,
                work_dir: row.get(7)?,
                branch_name: row.get(8)?,
                status: row.get(9)?,
                result_summary: row.get(10)?,
                diff_preview: row.get(11)?,
                merged: row.get::<_, i64>(12)? != 0,
                error: row.get(13)?,
                created_at: row.get(14)?,
                updated_at: row.get(15)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn add_swarm_message(&self, msg: &SwarmMessageRecord) -> AppResult<SwarmMessageRecord> {
        let conn = self.lock()?;
        let mut m = msg.clone();
        if m.id.trim().is_empty() {
            m.id = Uuid::new_v4().to_string();
        }
        if m.created_at.trim().is_empty() {
            m.created_at = Utc::now().to_rfc3339();
        }
        conn.execute(
            "INSERT INTO swarm_messages (id, session_id, sender, recipient, content, kind, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![m.id, m.session_id, m.sender, m.recipient, m.content, m.kind, m.created_at],
        )?;
        Ok(m)
    }

    pub fn list_swarm_messages(&self, session_id: &str) -> AppResult<Vec<SwarmMessageRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, session_id, sender, recipient, content, kind, created_at
             FROM swarm_messages WHERE session_id = ?1 ORDER BY created_at ASC, rowid ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |row| {
            Ok(SwarmMessageRecord {
                id: row.get(0)?,
                session_id: row.get(1)?,
                sender: row.get(2)?,
                recipient: row.get(3)?,
                content: row.get(4)?,
                kind: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    // ---- Checkpoints / Snapshot Rollback ----

    pub fn create_checkpoint(
        &self,
        id: &str,
        conversation_id: &str,
        message_id: Option<&str>,
        label: &str,
    ) -> AppResult<CheckpointRecord> {
        let conn = self.lock()?;
        let now = Utc::now().to_rfc3339();
        conn.execute(
            "INSERT OR IGNORE INTO checkpoints (id, conversation_id, message_id, label, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, conversation_id, message_id, label, now],
        )?;
        Ok(CheckpointRecord {
            id: id.to_string(),
            conversation_id: conversation_id.to_string(),
            message_id: message_id.map(String::from),
            label: label.to_string(),
            file_count: 0,
            created_at: now,
        })
    }

    pub fn record_checkpoint_file(
        &self,
        checkpoint_id: &str,
        rel_path: &str,
        existed: bool,
        original_content: Option<&str>,
    ) -> AppResult<()> {
        let conn = self.lock()?;
        let id = Uuid::new_v4().to_string();
        // INSERT OR IGNORE ensures the FIRST pre-edit snapshot in a turn is preserved.
        conn.execute(
            "INSERT OR IGNORE INTO checkpoint_files (id, checkpoint_id, rel_path, existed, original_content)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, checkpoint_id, rel_path, if existed { 1 } else { 0 }, original_content],
        )?;
        Ok(())
    }

    pub fn list_checkpoints(&self, conversation_id: &str) -> AppResult<Vec<CheckpointRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT c.id, c.conversation_id, c.message_id, c.label, c.created_at,
                    (SELECT COUNT(*) FROM checkpoint_files f WHERE f.checkpoint_id = c.id) AS file_count
             FROM checkpoints c
             WHERE c.conversation_id = ?1
               AND EXISTS (SELECT 1 FROM checkpoint_files f WHERE f.checkpoint_id = c.id)
             ORDER BY c.created_at DESC, c.rowid DESC",
        )?;
        let rows = stmt.query_map(params![conversation_id], |row| {
            Ok(CheckpointRecord {
                id: row.get(0)?,
                conversation_id: row.get(1)?,
                message_id: row.get(2)?,
                label: row.get(3)?,
                created_at: row.get(4)?,
                file_count: row.get::<_, i64>(5)?.max(0) as usize,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_checkpoint(&self, checkpoint_id: &str) -> AppResult<Option<CheckpointRecord>> {
        let conn = self.lock()?;
        let row = conn
            .query_row(
                "SELECT c.id, c.conversation_id, c.message_id, c.label, c.created_at,
                        (SELECT COUNT(*) FROM checkpoint_files f WHERE f.checkpoint_id = c.id) AS file_count
                 FROM checkpoints c WHERE c.id = ?1",
                params![checkpoint_id],
                |row| {
                    Ok(CheckpointRecord {
                        id: row.get(0)?,
                        conversation_id: row.get(1)?,
                        message_id: row.get(2)?,
                        label: row.get(3)?,
                        created_at: row.get(4)?,
                        file_count: row.get::<_, i64>(5)?.max(0) as usize,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn get_checkpoint_files(&self, checkpoint_id: &str) -> AppResult<Vec<CheckpointFileRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, checkpoint_id, rel_path, existed, original_content
             FROM checkpoint_files WHERE checkpoint_id = ?1 ORDER BY rel_path ASC",
        )?;
        let rows = stmt.query_map(params![checkpoint_id], |row| {
            Ok(CheckpointFileRecord {
                id: row.get(0)?,
                checkpoint_id: row.get(1)?,
                rel_path: row.get(2)?,
                existed: row.get::<_, i64>(3)? != 0,
                original_content: row.get(4)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn delete_empty_checkpoint(&self, checkpoint_id: &str) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM checkpoints WHERE id = ?1
             AND NOT EXISTS (SELECT 1 FROM checkpoint_files WHERE checkpoint_id = ?1)",
            params![checkpoint_id],
        )?;
        Ok(())
    }

    // ---- Local RAG Code Chunks ----

    pub fn replace_file_chunks(
        &self,
        project_id: &str,
        rel_path: &str,
        chunks: &[CodeChunkRecord],
    ) -> AppResult<()> {
        let mut conn = self.lock()?;
        let tx = conn.transaction()?;
        tx.execute(
            "DELETE FROM code_chunks WHERE project_id = ?1 AND rel_path = ?2",
            params![project_id, rel_path],
        )?;
        for c in chunks {
            let blob = c.embedding.as_ref().map(|vec| encode_f32_vec(vec));
            tx.execute(
                "INSERT INTO code_chunks
                 (id, project_id, rel_path, start_line, end_line, content, file_hash, embedding, model_name, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    c.id,
                    c.project_id,
                    c.rel_path,
                    c.start_line as i64,
                    c.end_line as i64,
                    c.content,
                    c.file_hash,
                    blob,
                    c.model_name,
                    c.updated_at
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get_indexed_file_hashes(&self, project_id: &str) -> AppResult<std::collections::HashMap<String, (String, Option<String>)>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT DISTINCT rel_path, file_hash, model_name FROM code_chunks WHERE project_id = ?1",
        )?;
        let rows = stmt.query_map(params![project_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, row.get::<_, Option<String>>(2)?))
        })?;
        let mut map = std::collections::HashMap::new();
        for r in rows {
            let (p, h, m) = r?;
            map.insert(p, (h, m));
        }
        Ok(map)
    }

    pub fn delete_project_file_chunks(&self, project_id: &str, rel_path: &str) -> AppResult<()> {
        let conn = self.lock()?;
        conn.execute(
            "DELETE FROM code_chunks WHERE project_id = ?1 AND rel_path = ?2",
            params![project_id, rel_path],
        )?;
        Ok(())
    }

    pub fn list_project_chunks(&self, project_id: &str) -> AppResult<Vec<CodeChunkRecord>> {
        let conn = self.lock()?;
        let mut stmt = conn.prepare(
            "SELECT id, project_id, rel_path, start_line, end_line, content, file_hash, embedding, model_name, updated_at
             FROM code_chunks WHERE project_id = ?1",
        )?;
        let rows = stmt.query_map(params![project_id], |row| {
            let blob: Option<Vec<u8>> = row.get(7)?;
            Ok(CodeChunkRecord {
                id: row.get(0)?,
                project_id: row.get(1)?,
                rel_path: row.get(2)?,
                start_line: row.get::<_, i64>(3)?.max(1) as usize,
                end_line: row.get::<_, i64>(4)?.max(1) as usize,
                content: row.get(5)?,
                file_hash: row.get(6)?,
                embedding: blob.map(|b| decode_f32_vec(&b)),
                model_name: row.get(8)?,
                updated_at: row.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn count_project_chunks(&self, project_id: &str) -> AppResult<(usize, usize)> {
        let conn = self.lock()?;
        let chunks: i64 = conn.query_row(
            "SELECT COUNT(*) FROM code_chunks WHERE project_id = ?1",
            params![project_id],
            |r| r.get(0),
        )?;
        let files: i64 = conn.query_row(
            "SELECT COUNT(DISTINCT rel_path) FROM code_chunks WHERE project_id = ?1",
            params![project_id],
            |r| r.get(0),
        )?;
        Ok((files.max(0) as usize, chunks.max(0) as usize))
    }
}

fn encode_f32_vec(vec: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vec.len() * 4);
    for v in vec {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn decode_f32_vec(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}
