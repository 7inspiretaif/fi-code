# FI Code — Local AI Coding Agent

FI Code is a desktop-native autonomous coding agent built with **Rust**, **Tauri 2**, **React + TypeScript**, **SQLite**, **tree-sitter**, and **Ollama** for 100% local AI inference.

## Features

- **Autonomous Agent Engine**: Multi-step reasoning loop with structured planning (`update_task_plan`), automatic context compaction, cancellation, tool retry handling, and project `AGENTS.md` support.
- **5 Agent Modes**: `Agent`, `Plan`, `Ask`, `Debug`, and `Review` (read-only modes strictly block file and command mutations).
- **24+ Built-in Tools**:
  - **Filesystem**: `list_files`, `read_file`, `write_file`, `create_file`, `edit_file`, `delete_file`, `move_file`, `search_files`, `search_in_files`
  - **Terminal**: `execute_command`, `run_build`, `run_tests`, `inspect_command_output`
  - **Code Intelligence**: `get_project_structure`, `detect_project_type`, `inspect_dependencies`, `find_symbol` (tree-sitter AST for Rust, TypeScript, TSX, JavaScript, Python), `find_references`, `analyze_errors`
  - **Git**: `git_status`, `git_diff`, `git_log`, `git_branch`, `git_commit`
- **Safety & Permissions**: Workspace boundary sandboxing, secret redaction, unified diff previews, and 3 permission levels (`Ask Before Actions`, `Standard Autonomy`, `Full Workspace Autonomy`) with mandatory confirmation for file deletions and high-risk commands.
- **Dynamic Ollama Integration & Model Manager**: Live `/api/tags`, `/api/show`, `/api/ps`, `/api/pull` (streaming progress & speed with cancellation), `/api/delete`, live Ollama library search, capability detection, and structured `<tool_call>` fallback engine for models without native tool calling.
- **Layered Model Settings & Profiles**: 5-layer configuration precedence (`Global Defaults < Profile < Model-Specific < Project Override < Conversation Override`), built-in and custom profiles, behavioral prompt customization separated from immutable core agent safety instructions, and JSON export/import.

## Development

Prerequisites:
- [Rust](https://rustup.rs/) (MSVC toolchain on Windows)
- [Node.js](https://nodejs.org/) (v18+)
- [Ollama](https://ollama.com/) running locally on `http://localhost:11434`

Commands:
```bash
npm install
npm run build
cd src-tauri && cargo test
npm run tauri dev
```
