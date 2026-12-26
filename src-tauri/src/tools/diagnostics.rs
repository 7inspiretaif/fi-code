use crate::error::AppResult;
use crate::tools::terminal::{run_shell_command, LastCommandStore};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticItem {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub severity: String, // "error" | "warning" | "info"
    pub code: Option<String>,
    pub message: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticsReport {
    pub project_type: String,
    pub command: String,
    pub items: Vec<DiagnosticItem>,
    pub error_count: usize,
    pub warning_count: usize,
    pub raw_output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestCaseResult {
    pub name: String,
    pub suite: Option<String>,
    pub status: String, // "passed" | "failed" | "ignored"
    pub duration_ms: Option<u64>,
    pub output: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestRunReport {
    pub command: String,
    pub success: bool,
    pub passed: usize,
    pub failed: usize,
    pub ignored: usize,
    pub duration_ms: u64,
    pub tests: Vec<TestCaseResult>,
    pub raw_output: String,
}

fn normalize_rel(file: &str) -> String {
    file.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_string()
}

/// Parses compiler/type-checker output from `rustc`/`cargo`, `tsc`, `eslint`, and `go vet`.
pub fn parse_diagnostics_output(output: &str, prefix_dir: Option<&str>) -> Vec<DiagnosticItem> {
    let mut items = Vec::new();

    // Rust: error[E0308]: mismatched types\n --> src/main.rs:12:5
    let re_rust_head = Regex::new(r"^(error|warning)(?:\[(E\d+|[^\]]+)\])?:\s*(.+)$").unwrap();
    let re_rust_loc = Regex::new(r"^\s*-->\s+([^:\s][^:]*):(\d+):(\d+)").unwrap();

    // TypeScript: src/App.tsx(12,5): error TS2322: ...
    //         or: src/App.tsx:12:5 - error TS2322: ...
    let re_tsc_paren =
        Regex::new(r"^([^\s(]+)\((\d+),(\d+)\):\s*(error|warning)\s+(TS\d+):\s*(.+)$").unwrap();
    let re_tsc_colon =
        Regex::new(r"^([^\s:]+):(\d+):(\d+)\s*-\s*(error|warning)\s+(TS\d+):\s*(.+)$").unwrap();

    // Generic Go / flake8 / gcc: path/file.go:12:5: message
    let re_generic =
        Regex::new(r"^([A-Za-z0-9_./\\-]+\.(?:go|py|c|cpp|h|hpp|js|jsx|ts|tsx)):(\d+):(\d+):\s*(.+)$")
            .unwrap();

    let lines: Vec<&str> = output.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i].trim_end();

        if let Some(cap) = re_tsc_paren.captures(line) {
            items.push(DiagnosticItem {
                file: normalize_rel(&cap[1]),
                line: cap[2].parse().unwrap_or(1),
                column: cap[3].parse().unwrap_or(1),
                severity: cap[4].to_lowercase(),
                code: Some(cap[5].to_string()),
                message: cap[6].trim().to_string(),
                source: "tsc".to_string(),
            });
            i += 1;
            continue;
        }
        if let Some(cap) = re_tsc_colon.captures(line) {
            items.push(DiagnosticItem {
                file: normalize_rel(&cap[1]),
                line: cap[2].parse().unwrap_or(1),
                column: cap[3].parse().unwrap_or(1),
                severity: cap[4].to_lowercase(),
                code: Some(cap[5].to_string()),
                message: cap[6].trim().to_string(),
                source: "tsc".to_string(),
            });
            i += 1;
            continue;
        }

        if let Some(cap) = re_rust_head.captures(line) {
            let sev = cap[1].to_lowercase();
            let code = cap.get(2).map(|m| m.as_str().to_string());
            let message = cap[3].trim().to_string();
            // Skip summary lines like "error: could not compile ..."
            if !message.starts_with("could not compile") && !message.starts_with("aborting due to")
            {
                if i + 1 < lines.len() {
                    if let Some(loc) = re_rust_loc.captures(lines[i + 1]) {
                        let mut file = normalize_rel(&loc[1]);
                        if let Some(prefix) = prefix_dir {
                            if !file.starts_with(prefix) && !file.contains(':') {
                                file = format!("{}/{}", prefix.trim_end_matches('/'), file);
                            }
                        }
                        items.push(DiagnosticItem {
                            file,
                            line: loc[2].parse().unwrap_or(1),
                            column: loc[3].parse().unwrap_or(1),
                            severity: sev,
                            code,
                            message,
                            source: "rustc".to_string(),
                        });
                        i += 2;
                        continue;
                    }
                }
            }
        }

        if let Some(cap) = re_generic.captures(line) {
            let msg = cap[4].trim().to_string();
            let lower = msg.to_lowercase();
            let severity = if lower.contains("warning") {
                "warning"
            } else {
                "error"
            };
            items.push(DiagnosticItem {
                file: normalize_rel(&cap[1]),
                line: cap[2].parse().unwrap_or(1),
                column: cap[3].parse().unwrap_or(1),
                severity: severity.to_string(),
                code: None,
                message: msg,
                source: "linter".to_string(),
            });
        }

        i += 1;
    }

    items
}

/// Parses `cargo test`, `pytest`, or `go test` output into structured per-test results.
pub fn parse_test_output(output: &str) -> Vec<TestCaseResult> {
    let mut results = Vec::new();
    let re_cargo = Regex::new(r"^test\s+([^\s]+)\s+\.\.\.\s+(ok|FAILED|ignored)\s*$").unwrap();
    let re_pytest = Regex::new(r"^([^\s]+::[^\s]+)\s+(PASSED|FAILED|SKIPPED)").unwrap();
    let re_go = Regex::new(r"^---\s+(PASS|FAIL|SKIP):\s+([^\s]+)").unwrap();

    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(cap) = re_cargo.captures(trimmed) {
            let raw_name = cap[1].to_string();
            let status = match &cap[2] {
                "ok" => "passed",
                "FAILED" => "failed",
                _ => "ignored",
            };
            let (suite, name) = match raw_name.rsplit_once("::") {
                Some((s, n)) => (Some(s.to_string()), n.to_string()),
                None => (None, raw_name),
            };
            results.push(TestCaseResult {
                name,
                suite,
                status: status.to_string(),
                duration_ms: None,
                output: None,
            });
            continue;
        }
        if let Some(cap) = re_pytest.captures(trimmed) {
            let raw = cap[1].to_string();
            let status = match &cap[2] {
                "PASSED" => "passed",
                "FAILED" => "failed",
                _ => "ignored",
            };
            let (suite, name) = match raw.split_once("::") {
                Some((s, n)) => (Some(s.to_string()), n.to_string()),
                None => (None, raw),
            };
            results.push(TestCaseResult {
                name,
                suite,
                status: status.to_string(),
                duration_ms: None,
                output: None,
            });
            continue;
        }
        if let Some(cap) = re_go.captures(trimmed) {
            let status = match &cap[1] {
                "PASS" => "passed",
                "FAIL" => "failed",
                _ => "ignored",
            };
            results.push(TestCaseResult {
                name: cap[2].to_string(),
                suite: None,
                status: status.to_string(),
                duration_ms: None,
                output: None,
            });
        }
    }

    results
}

pub async fn run_workspace_diagnostics(
    workspace_root: &Path,
    store: &LastCommandStore,
) -> AppResult<DiagnosticsReport> {
    let mut items = Vec::new();
    let mut commands = Vec::new();
    let mut raw_parts = Vec::new();
    let mut project_types = Vec::new();

    if workspace_root.join("tsconfig.json").exists() {
        project_types.push("TypeScript");
        let cmd = "npx tsc --noEmit";
        commands.push(cmd.to_string());
        if let Ok(rec) = run_shell_command(workspace_root, cmd, 60, store).await {
            let combined = format!("{}\n{}", rec.stdout, rec.stderr);
            items.extend(parse_diagnostics_output(&combined, None));
            raw_parts.push(format!("=== {cmd} ===\n{combined}"));
        }
    }

    if workspace_root.join("src-tauri/Cargo.toml").exists() {
        project_types.push("Tauri/Rust");
        let cmd = "cargo check --manifest-path src-tauri/Cargo.toml --message-format=short";
        commands.push(cmd.to_string());
        if let Ok(rec) = run_shell_command(workspace_root, cmd, 120, store).await {
            let combined = format!("{}\n{}", rec.stdout, rec.stderr);
            items.extend(parse_diagnostics_output(&combined, Some("src-tauri")));
            // Fallback: also parse short-format lines `src/foo.rs:12:5: error[E...]: ...`
            if items.is_empty() {
                let re_short = Regex::new(
                    r"^([^\s:]+\.rs):(\d+):(\d+):\s*(error|warning)(?:\[([^\]]+)\])?:\s*(.+)$",
                )
                .unwrap();
                for l in combined.lines() {
                    if let Some(cap) = re_short.captures(l.trim()) {
                        let mut file = normalize_rel(&cap[1]);
                        if !file.starts_with("src-tauri") {
                            file = format!("src-tauri/{file}");
                        }
                        items.push(DiagnosticItem {
                            file,
                            line: cap[2].parse().unwrap_or(1),
                            column: cap[3].parse().unwrap_or(1),
                            severity: cap[4].to_lowercase(),
                            code: cap.get(5).map(|m| m.as_str().to_string()),
                            message: cap[6].trim().to_string(),
                            source: "rustc".to_string(),
                        });
                    }
                }
            }
            raw_parts.push(format!("=== {cmd} ===\n{combined}"));
        }
    } else if workspace_root.join("Cargo.toml").exists() {
        project_types.push("Rust");
        let cmd = "cargo check --message-format=human";
        commands.push(cmd.to_string());
        if let Ok(rec) = run_shell_command(workspace_root, cmd, 120, store).await {
            let combined = format!("{}\n{}", rec.stdout, rec.stderr);
            items.extend(parse_diagnostics_output(&combined, None));
            raw_parts.push(format!("=== {cmd} ===\n{combined}"));
        }
    }

    if commands.is_empty() && workspace_root.join("go.mod").exists() {
        project_types.push("Go");
        let cmd = "go vet ./...";
        commands.push(cmd.to_string());
        if let Ok(rec) = run_shell_command(workspace_root, cmd, 60, store).await {
            let combined = format!("{}\n{}", rec.stdout, rec.stderr);
            items.extend(parse_diagnostics_output(&combined, None));
            raw_parts.push(format!("=== {cmd} ===\n{combined}"));
        }
    }

    let error_count = items.iter().filter(|i| i.severity == "error").count();
    let warning_count = items.iter().filter(|i| i.severity == "warning").count();

    Ok(DiagnosticsReport {
        project_type: if project_types.is_empty() {
            "Generic".to_string()
        } else {
            project_types.join(" + ")
        },
        command: if commands.is_empty() {
            "(no checker detected)".to_string()
        } else {
            commands.join(" ; ")
        },
        items,
        error_count,
        warning_count,
        raw_output: raw_parts.join("\n\n"),
    })
}

pub async fn run_workspace_tests(
    workspace_root: &Path,
    filter: Option<&str>,
    store: &LastCommandStore,
) -> AppResult<TestRunReport> {
    let f = filter.unwrap_or("").trim();
    let command = if workspace_root.join("src-tauri/Cargo.toml").exists() {
        if f.is_empty() {
            "cargo test --manifest-path src-tauri/Cargo.toml".to_string()
        } else {
            format!("cargo test --manifest-path src-tauri/Cargo.toml {f}")
        }
    } else if workspace_root.join("Cargo.toml").exists() {
        if f.is_empty() {
            "cargo test".to_string()
        } else {
            format!("cargo test {f}")
        }
    } else if workspace_root.join("pyproject.toml").exists()
        || workspace_root.join("pytest.ini").exists()
    {
        if f.is_empty() {
            "pytest -v".to_string()
        } else {
            format!("pytest -v -k {f}")
        }
    } else if workspace_root.join("go.mod").exists() {
        if f.is_empty() {
            "go test -v ./...".to_string()
        } else {
            format!("go test -v -run {f} ./...")
        }
    } else if workspace_root.join("package.json").exists() {
        if f.is_empty() {
            "npm test".to_string()
        } else {
            format!("npm test -- {f}")
        }
    } else {
        return Ok(TestRunReport {
            command: "(no test runner detected)".to_string(),
            success: false,
            passed: 0,
            failed: 0,
            ignored: 0,
            duration_ms: 0,
            tests: Vec::new(),
            raw_output: "No Cargo.toml, package.json, pyproject.toml, or go.mod found.".to_string(),
        });
    };

    let rec = run_shell_command(workspace_root, &command, 180, store).await?;
    let raw_output = format!("{}\n{}", rec.stdout, rec.stderr);
    let tests = parse_test_output(&raw_output);
    let passed = tests.iter().filter(|t| t.status == "passed").count();
    let failed = tests.iter().filter(|t| t.status == "failed").count();
    let ignored = tests.iter().filter(|t| t.status == "ignored").count();

    Ok(TestRunReport {
        command,
        success: rec.success && failed == 0,
        passed,
        failed,
        ignored,
        duration_ms: rec.duration_ms.max(0) as u64,
        tests,
        raw_output,
    })
}
