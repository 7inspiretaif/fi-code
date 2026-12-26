use crate::config::{AgentMode, PermissionLevel};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum PermissionDecision {
    Allow,
    RequireApproval { reason: String, risk_level: String },
    Deny { reason: String },
}

const IMPORTANT_FILES: &[&str] = &[
    "cargo.toml",
    "cargo.lock",
    "package.json",
    "package-lock.json",
    "tsconfig.json",
    "tauri.conf.json",
    ".env",
    ".env.local",
    "pyproject.toml",
    "go.mod",
    "agents.md",
    ".gitignore",
];

const DANGEROUS_COMMAND_PATTERNS: &[&str] = &[
    "rm -rf",
    "rm -fr",
    "del /s",
    "rmdir /s",
    "rd /s",
    "format ",
    "diskpart",
    "mkfs",
    "dd if=",
    "shutdown",
    "reboot",
    "reg add",
    "reg delete",
    "net user",
    "net localgroup",
    "icacls",
    "takeown",
    "chmod 777",
    "chown ",
    "sudo ",
    "runas ",
    "setx ",
    "bcdedit",
    "cipher /w",
    "powershell -enc",
    "invoke-webrequest",
    "iex(",
    "git push --force",
    "git reset --hard",
    "git clean -fd",
];

const READ_ONLY_COMMAND_PREFIXES: &[&str] = &[
    "cargo check",
    "cargo test",
    "cargo clippy",
    "cargo --version",
    "npm test",
    "npm run lint",
    "npm run typecheck",
    "tsc --noemit",
    "pytest",
    "go test",
    "git status",
    "git diff",
    "git log",
    "git branch --list",
    "ls",
    "dir",
    "cat ",
    "echo ",
    "rustc --version",
    "node --version",
];

pub fn is_dangerous_command(cmd: &str) -> Option<&'static str> {
    let lower = cmd.to_lowercase();
    for pat in DANGEROUS_COMMAND_PATTERNS {
        if lower.contains(pat) {
            return Some(pat);
        }
    }
    None
}

pub fn is_important_file(path: &str) -> bool {
    let file_name = std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_lowercase();
    IMPORTANT_FILES.iter().any(|f| *f == file_name)
}

pub fn evaluate_tool_permission(
    tool_name: &str,
    args: &Value,
    mode: &AgentMode,
    level: &PermissionLevel,
    file_already_exists: bool,
) -> PermissionDecision {
    // 1. Mode restrictions (Plan, Ask, Review cannot mutate files or git or run arbitrary mutations)
    let is_mutating_tool = matches!(
        tool_name,
        "write_file"
            | "edit_file"
            | "create_file"
            | "delete_file"
            | "move_file"
            | "git_commit"
    );

    if !mode.allows_writes() && is_mutating_tool {
        return PermissionDecision::Deny {
            reason: format!(
                "Mode '{}' is read-only and cannot execute '{}'. Switch to Agent or Debug mode to apply changes.",
                mode.as_str(),
                tool_name
            ),
        };
    }

    if tool_name == "execute_command" && !mode.allows_terminal_mutations() {
        let cmd = args
            .get("command")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_lowercase();
        let is_safe_readonly = READ_ONLY_COMMAND_PREFIXES
            .iter()
            .any(|p| cmd.starts_with(p));
        if !is_safe_readonly {
            return PermissionDecision::Deny {
                reason: format!(
                    "Mode '{}' only permits read-only inspection commands; '{}' was blocked.",
                    mode.as_str(),
                    cmd
                ),
            };
        }
    }

    // 2. Always protect against dangerous/system-level commands regardless of autonomy level
    if tool_name == "execute_command" {
        let cmd = args.get("command").and_then(|v| v.as_str()).unwrap_or("");
        if let Some(pat) = is_dangerous_command(cmd) {
            return PermissionDecision::RequireApproval {
                reason: format!(
                    "Command matches high-risk/system pattern ('{pat}') and always requires explicit confirmation."
                ),
                risk_level: "high".to_string(),
            };
        }
    }

    // 3. Deleting files ALWAYS requires explicit approval per safety policy
    if tool_name == "delete_file" {
        let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
        return PermissionDecision::RequireApproval {
            reason: format!("Deleting file '{path}' requires user confirmation."),
            risk_level: "high".to_string(),
        };
    }

    // 4. Read-only / intelligence tools are always allowed
    let is_readonly_tool = matches!(
        tool_name,
        "list_files"
            | "read_file"
            | "search_files"
            | "search_in_files"
            | "inspect_command_output"
            | "read_active_terminal"
            | "get_project_structure"
            | "detect_project_type"
            | "inspect_dependencies"
            | "find_symbol"
            | "find_references"
            | "analyze_errors"
            | "git_status"
            | "git_diff"
            | "git_log"
            | "update_task_plan"
            | "web_search"
            | "fetch_webpage"
    );

    if is_readonly_tool {
        return PermissionDecision::Allow;
    }

    // 5. Evaluate permission level for mutating / terminal / git tools
    match level {
        PermissionLevel::AskBeforeActions => PermissionDecision::RequireApproval {
            reason: format!("Permission level is 'Ask Before Actions': confirm executing '{tool_name}'."),
            risk_level: "medium".to_string(),
        },
        PermissionLevel::StandardAutonomy => {
            if tool_name == "write_file" && file_already_exists {
                let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
                if is_important_file(path) {
                    return PermissionDecision::RequireApproval {
                        reason: format!("Overwriting important project file '{path}' requires confirmation."),
                        risk_level: "high".to_string(),
                    };
                }
                return PermissionDecision::RequireApproval {
                    reason: format!("Overwriting existing file '{path}' — review diff before applying."),
                    risk_level: "medium".to_string(),
                };
            }
            if matches!(tool_name, "execute_command" | "git_commit" | "move_file") {
                return PermissionDecision::RequireApproval {
                    reason: format!("Standard Autonomy requires approval for '{tool_name}'."),
                    risk_level: "medium".to_string(),
                };
            }
            // edit_file, create_file, run_build, run_tests, git_branch (list/switch) allowed in standard autonomy
            PermissionDecision::Allow
        }
        PermissionLevel::FullWorkspaceAutonomy => PermissionDecision::Allow,
    }
}

pub fn evaluate_plugin_tool_permission(
    tool_name: &str,
    plugin_id: &str,
    mutating: bool,
    mode: &AgentMode,
    level: &PermissionLevel,
) -> PermissionDecision {
    if mutating && !mode.allows_writes() {
        return PermissionDecision::Deny {
            reason: format!(
                "Mode '{}' is read-only and cannot execute mutating plugin tool '{}' (from plugin '{}').",
                mode.as_str(),
                tool_name,
                plugin_id
            ),
        };
    }

    match level {
        PermissionLevel::AskBeforeActions => PermissionDecision::RequireApproval {
            reason: format!(
                "Permission level 'Ask Before Actions': confirm plugin tool '{}' (plugin '{}').",
                tool_name, plugin_id
            ),
            risk_level: if mutating { "high" } else { "medium" }.to_string(),
        },
        PermissionLevel::StandardAutonomy => {
            if mutating {
                PermissionDecision::RequireApproval {
                    reason: format!(
                        "Standard Autonomy requires approval for mutating plugin tool '{}' (plugin '{}').",
                        tool_name, plugin_id
                    ),
                    risk_level: "medium".to_string(),
                }
            } else {
                PermissionDecision::Allow
            }
        }
        PermissionLevel::FullWorkspaceAutonomy => PermissionDecision::Allow,
    }
}

/// Redacts sensitive environment variable values or token-like strings from text before sending to AI/logs.
pub fn redact_secrets(input: &str) -> String {
    let mut out = input.to_string();
    let sensitive_keys = [
        "API_KEY",
        "SECRET_KEY",
        "ACCESS_TOKEN",
        "AUTH_TOKEN",
        "PRIVATE_KEY",
        "PASSWORD",
        "AWS_SECRET_ACCESS_KEY",
        "GITHUB_TOKEN",
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
    ];
    for (k, v) in std::env::vars() {
        let ku = k.to_uppercase();
        if v.len() >= 8 && sensitive_keys.iter().any(|s| ku.contains(s)) {
            out = out.replace(&v, "[REDACTED]");
        }
    }
    out
}
