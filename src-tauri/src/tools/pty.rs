use crate::error::{AppError, AppResult};
use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

const MAX_BUFFER_BYTES: usize = 48 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellOption {
    pub id: String,
    pub label: String,
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PtyOutputEvent {
    pub session_id: String,
    pub data: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PtyExitEvent {
    pub session_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PtySessionInfo {
    pub session_id: String,
    pub shell_label: String,
    pub cwd: String,
}

struct PtyInstance {
    info: PtySessionInfo,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    buffer: Arc<Mutex<String>>,
}

#[derive(Clone, Default)]
pub struct PtySessionManager {
    sessions: Arc<Mutex<HashMap<String, PtyInstance>>>,
    active_session_id: Arc<Mutex<Option<String>>>,
}

impl PtySessionManager {
    pub fn spawn_session(
        &self,
        session_id: String,
        shell: &ShellOption,
        cols: u16,
        rows: u16,
        cwd: Option<&Path>,
        app: AppHandle,
    ) -> AppResult<PtySessionInfo> {
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: rows.max(10),
                cols: cols.max(20),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| AppError::Other(format!("Failed to open PTY: {e}")))?;

        let mut cmd = CommandBuilder::new(&shell.program);
        for arg in &shell.args {
            cmd.arg(arg);
        }

        let work_dir = cwd
            .filter(|p| p.is_dir())
            .map(|p| p.to_path_buf())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        cmd.cwd(&work_dir);

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| AppError::Other(format!("Failed to spawn '{}': {e}", shell.program)))?;

        let mut reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| AppError::Other(format!("Failed to clone PTY reader: {e}")))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| AppError::Other(format!("Failed to take PTY writer: {e}")))?;

        let buffer = Arc::new(Mutex::new(String::new()));
        let buf_clone = buffer.clone();
        let sid_clone = session_id.clone();
        let sessions_ref = self.sessions.clone();
        let app_clone = app.clone();

        std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            loop {
                match reader.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let text = String::from_utf8_lossy(&chunk[..n]).to_string();
                        if let Ok(mut b) = buf_clone.lock() {
                            b.push_str(&text);
                            if b.len() > MAX_BUFFER_BYTES {
                                let excess = b.len() - MAX_BUFFER_BYTES;
                                let drain_at = b
                                    .char_indices()
                                    .find(|(idx, _)| *idx >= excess)
                                    .map(|(idx, _)| idx)
                                    .unwrap_or(excess);
                                b.drain(..drain_at);
                            }
                        }
                        let _ = app_clone.emit(
                            "pty_output",
                            PtyOutputEvent {
                                session_id: sid_clone.clone(),
                                data: text,
                            },
                        );
                    }
                }
            }
            if let Ok(mut map) = sessions_ref.lock() {
                map.remove(&sid_clone);
            }
            let _ = app_clone.emit(
                "pty_exit",
                PtyExitEvent {
                    session_id: sid_clone,
                },
            );
        });

        let info = PtySessionInfo {
            session_id: session_id.clone(),
            shell_label: shell.label.clone(),
            cwd: work_dir.to_string_lossy().to_string(),
        };

        {
            let mut map = self
                .sessions
                .lock()
                .map_err(|_| AppError::Other("PTY map poisoned".into()))?;
            map.insert(
                session_id.clone(),
                PtyInstance {
                    info: info.clone(),
                    master: pair.master,
                    writer,
                    child,
                    buffer,
                },
            );
        }

        if let Ok(mut active) = self.active_session_id.lock() {
            *active = Some(session_id);
        }

        Ok(info)
    }

    pub fn set_active(&self, session_id: &str) {
        if let Ok(mut active) = self.active_session_id.lock() {
            *active = Some(session_id.to_string());
        }
    }

    pub fn write(&self, session_id: &str, data: &str) -> AppResult<()> {
        let mut map = self
            .sessions
            .lock()
            .map_err(|_| AppError::Other("PTY map poisoned".into()))?;
        let inst = map
            .get_mut(session_id)
            .ok_or_else(|| AppError::NotFound(format!("PTY session '{session_id}' not found")))?;
        inst.writer.write_all(data.as_bytes())?;
        inst.writer.flush()?;
        Ok(())
    }

    pub fn resize(&self, session_id: &str, cols: u16, rows: u16) -> AppResult<()> {
        let map = self
            .sessions
            .lock()
            .map_err(|_| AppError::Other("PTY map poisoned".into()))?;
        let inst = map
            .get(session_id)
            .ok_or_else(|| AppError::NotFound(format!("PTY session '{session_id}' not found")))?;
        inst.master
            .resize(PtySize {
                rows: rows.max(5),
                cols: cols.max(10),
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| AppError::Other(format!("PTY resize failed: {e}")))?;
        Ok(())
    }

    pub fn close(&self, session_id: &str) -> AppResult<()> {
        let mut map = self
            .sessions
            .lock()
            .map_err(|_| AppError::Other("PTY map poisoned".into()))?;
        if let Some(mut inst) = map.remove(session_id) {
            let _ = inst.child.kill();
        }
        Ok(())
    }

    pub fn read_clean_buffer(&self, session_id: Option<&str>, tail_lines: usize) -> AppResult<Value> {
        let map = self
            .sessions
            .lock()
            .map_err(|_| AppError::Other("PTY map poisoned".into()))?;

        let target_id = match session_id {
            Some(id) => Some(id.to_string()),
            None => self
                .active_session_id
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .filter(|id| map.contains_key(id))
                .or_else(|| map.keys().next().cloned()),
        };

        let Some(sid) = target_id else {
            return Err(AppError::NotFound(
                "No active interactive PTY terminal session is open.".to_string(),
            ));
        };

        let inst = map
            .get(&sid)
            .ok_or_else(|| AppError::NotFound(format!("PTY session '{sid}' not found")))?;
        let raw = inst
            .buffer
            .lock()
            .map(|b| b.clone())
            .unwrap_or_default();
        let clean = strip_ansi_codes(&raw);
        let lines: Vec<&str> = clean.lines().collect();
        let start = lines.len().saturating_sub(tail_lines.clamp(10, 400));
        let excerpt = lines[start..].join("\n");

        Ok(json!({
            "session_id": sid,
            "shell": inst.info.shell_label,
            "cwd": inst.info.cwd,
            "total_lines": lines.len(),
            "output": excerpt
        }))
    }
}

pub fn strip_ansi_codes(input: &str) -> String {
    let osc_re = Regex::new(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)").unwrap();
    let csi_re = Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]").unwrap();
    let esc_re = Regex::new(r"\x1b[@-Z\\-_]").unwrap();

    let step1 = osc_re.replace_all(input, "");
    let step2 = csi_re.replace_all(&step1, "");
    let step3 = esc_re.replace_all(&step2, "");
    step3.replace('\r', "")
}

pub fn detect_available_shells() -> Vec<ShellOption> {
    let mut shells = Vec::new();

    #[cfg(target_os = "windows")]
    {
        if which_exists("pwsh.exe") {
            shells.push(ShellOption {
                id: "pwsh".to_string(),
                label: "PowerShell 7".to_string(),
                program: "pwsh.exe".to_string(),
                args: vec!["-NoLogo".to_string()],
            });
        }
        shells.push(ShellOption {
            id: "powershell".to_string(),
            label: "PowerShell".to_string(),
            program: "powershell.exe".to_string(),
            args: vec!["-NoLogo".to_string()],
        });
        shells.push(ShellOption {
            id: "cmd".to_string(),
            label: "Command Prompt".to_string(),
            program: "cmd.exe".to_string(),
            args: vec![],
        });

        let git_bash = Path::new(r"C:\Program Files\Git\bin\bash.exe");
        if git_bash.is_file() {
            shells.push(ShellOption {
                id: "git-bash".to_string(),
                label: "Git Bash".to_string(),
                program: git_bash.to_string_lossy().to_string(),
                args: vec!["--login".to_string(), "-i".to_string()],
            });
        }

        if which_exists("wsl.exe") {
            shells.push(ShellOption {
                id: "wsl".to_string(),
                label: "WSL".to_string(),
                program: "wsl.exe".to_string(),
                args: vec![],
            });
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(default_sh) = std::env::var("SHELL") {
            if !default_sh.trim().is_empty() {
                let label = Path::new(&default_sh)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("Default Shell")
                    .to_string();
                shells.push(ShellOption {
                    id: "default".to_string(),
                    label,
                    program: default_sh,
                    args: vec![],
                });
            }
        }
        for (id, label, prog) in [("bash", "Bash", "bash"), ("sh", "sh", "sh")] {
            if which_exists(prog) && !shells.iter().any(|s| s.program.ends_with(prog)) {
                shells.push(ShellOption {
                    id: id.to_string(),
                    label: label.to_string(),
                    program: prog.to_string(),
                    args: vec![],
                });
            }
        }
    }

    shells
}

fn which_exists(binary: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| dir.join(binary).is_file())
}

pub fn tool_read_active_terminal(pty: &PtySessionManager, args: &Value) -> AppResult<Value> {
    let session_id = args.get("session_id").and_then(|v| v.as_str());
    let tail_lines = args
        .get("tail_lines")
        .and_then(|v| v.as_u64())
        .unwrap_or(100) as usize;
    pty.read_clean_buffer(session_id, tail_lines)
}
