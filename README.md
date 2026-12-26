<div align="center">

<img src="docs/brand/fi-code-mark.svg" alt="FI Code" width="84" height="84" />

# FI Code

**Local autonomous AI coding IDE built with Rust, Tauri 2, React, SQLite, and Ollama.**

Run a full coding workbench on your own machine — no cloud API keys, no subscriptions, full workspace control.

[![Release](https://img.shields.io/github/v/release/7inspiretaif/fi-code?label=release&style=flat-square)](https://github.com/7inspiretaif/fi-code/releases)
[![Build](https://img.shields.io/github/actions/workflow/status/7inspiretaif/fi-code/release.yml?branch=main&label=windows%20build&style=flat-square)](https://github.com/7inspiretaif/fi-code/actions)
[![Stack](https://img.shields.io/badge/stack-Tauri%202%20%7C%20Rust%20%7C%20React%20%7C%20Ollama-19191b?style=flat-square)](#architecture)

[Download Installer](https://github.com/7inspiretaif/fi-code/releases) · [Features](#features) · [Quick Start](#quick-start) · [Development](#development)

</div>

---

## Preview

### IDE Workbench — CodeMirror 6, PTY Terminal & FI Agent
![FI Code IDE Workbench](docs/previews/ide-workbench.jpg)

### Settings — Graphite Theme (System / Light / Dark), Local RAG & Animations
![FI Code Settings](docs/previews/settings-ui.jpg)

> *Preview visuals represent the FI Code graphite workspace UI. You can replace files in `docs/previews/` with fresh captures from your local build at any time.*

---

## Features

### Core Coding Workbench
- **Editable Code Editor (CodeMirror 6)** — syntax highlighting for Rust, TypeScript/JS, Python, JSON, CSS, HTML, and Markdown; search (`Ctrl+F`), save (`Ctrl+S`), unsaved tab indicator (`●`), and inline diagnostic markers.
- **Checkpoints & Rollback (SQLite)** — automatic pre-turn snapshots before the agent modifies, creates, moves, or deletes files. Inspect revert diffs and restore multi-file changes in one click.
- **Interactive PTY Terminal** — real shell sessions (`PowerShell`, `CMD`, `Bash`, etc.) powered by `xterm.js` with copy/paste, resize throttling, and **Ask Agent to Fix** from selected output or the last 80 lines.
- **Live Diagnostics (`Problems` Drawer) & Test Runner (`Tests` Drawer)** — parses `rustc`/`cargo`, `tsc`, linter, `cargo test`, `pytest`, and `go test` output into clickable rows that jump directly to the failing line in the editor, with one-click **Fix** / **Debug Failing Test** actions.

### Autonomous FI Agent
- **6 Modes with Auto Routing** — `Auto`, `Agent`, `Plan`, `Ask`, `Debug`, and `Review`. Read-only modes strictly block file and command mutations.
- **Contextual `@Mentions` & `/Slash Commands`** — type `@file:`, `@symbol:`, `@terminal`, or `@git` to attach context inline; type `/auto`, `/agent`, `/plan`, `/ask`, `/debug`, `/review`, `/swarm`, `/index`, or `/clear` for instant actions.
- **Local Semantic Search (RAG)** — incremental file chunking stored in SQLite (`code_chunks`) using Ollama's `/api/embed` endpoint with automatic embedding model detection and keyword search fallback.
- **Vision / Multimodal Input** — attach, drag-and-drop, or paste (`Ctrl+V`) screenshots directly into the composer. Warns cleanly if the selected model does not support vision.
- **Agent Swarm Orchestration** — run parallel `Researcher`, `Coder`, and `Reviewer` workers in isolated workspaces, inspect diffs on the shared message board, and merge or discard worker changes.
- **25+ Built-in Tools** — Filesystem, Terminal, PTY reading, Tree-sitter AST code intelligence (`find_symbol`, `find_references`), Semantic Search (`semantic_search`), Git (`status`, `diff`, `log`, `branch`, `commit`), and optional Web Browsing (`web_search`, `fetch_webpage`).

### Extensibility, Models & Polish
- **Plugins, MCP & Built-in Skills** — supports local MCP stdio servers, CLI tool plugins, and `SKILL.md` rule packs, scoped globally or per project. Ships with 6 built-in skills:
  - *Clean Code & Refactoring* (on by default)
  - *Systematic Debugging* (on by default)
  - *Testing & Verification* (on by default)
  - *Security & Safety Review*
  - *Modern UI & UX Craft*
  - *Git & Diff Hygiene*
- **Dynamic Ollama Model Manager** — browse the Ollama library, pull models with live progress/speed and cancel support, inspect capabilities (`chat`, `coding`, `vision`, `native_tools`, `thinking`, `embedding`), load/unload running models, and tune 5-layer configuration precedence (`Global < Profile < Model < Project < Conversation`).
- **Calm Graphite UI** — `System`, `Light`, and `Dark` theme modes, grouped searchable Settings sidebar, optional **Smooth animations** toggle (for lower GPU/CPU usage), and keyboard-driven Command Palette (`Ctrl+K`) + terminal toggle (`` Ctrl+` ``).

### Safety & Permissions
- Strict workspace boundary sandboxing on file paths.
- Secret redaction in logs and plugin output.
- Unified diff previews and 3 permission policies: `Ask Before Actions`, `Standard Autonomy`, and `Full Workspace Autonomy`.

---

## Quick Start

### Option A — Download Installer (Windows)
1. Go to [Releases](https://github.com/7inspiretaif/fi-code/releases).
2. Download the latest **NSIS setup (`.exe`)** or **`.msi`** installer.
3. Make sure [Ollama](https://ollama.com/) is installed and running locally at `http://localhost:11434`.
4. Pull at least one coding model (for example `ollama pull qwen3.5:4b`).

### Option B — Build from Source

**Prerequisites:**
- [Rust](https://rustup.rs/) (MSVC toolchain on Windows)
- [Node.js](https://nodejs.org/) v18+
- [Ollama](https://ollama.com/) running on `http://localhost:11434`

```powershell
git clone https://github.com/7inspiretaif/fi-code.git
cd fi-code
npm install

# Run in development mode
npm run tauri dev

# Build installers (NSIS .exe + .msi) & portable .exe
npm run tauri build
```

---

## Verification & Tests

```powershell
# Frontend type-check & production bundle
npm run build

# Backend unit tests & build
cargo test --manifest-path src-tauri/Cargo.toml
cargo build --manifest-path src-tauri/Cargo.toml
```

---

## Architecture

```text
fi-code/
├── src/                        # React 18 + TypeScript + Zustand frontend
│   ├── components/             # CenterWorkbench, CodeMirrorEditor, ChatWorkspace,
│   │                           # ComposerAutocomplete, PtyTerminalPanel, ProblemsPanel,
│   │                           # TestRunnerPanel, SwarmPanel, Sidebar, Titlebar
│   ├── pages/                  # ModelManagerPage, PluginsPage, SettingsPage
│   ├── services/api.ts         # Tauri IPC bindings & event subscriptions
│   ├── stores/useAppStore.ts   # Batched 60fps streaming state & app store
│   └── styles/theme.css        # Graphite dark/light ramp & optional motion layer
├── src-tauri/                  # Rust + Tauri 2 backend
│   └── src/
│       ├── agent/              # Engine loop, context/vision, checkpoints, planner, swarm
│       ├── ai/                 # Ollama client (/api/chat, /api/embed, /api/pull, /api/ps)
│       ├── database/           # SQLite schema & CRUD (conversations, checkpoints, RAG chunks)
│       ├── plugins/            # MCP stdio loader, plugin manager & 6 built-in skills
│       ├── project/            # Workspace sandbox, file watcher & local RAG indexer
│       └── tools/              # Filesystem, PTY, terminal, diagnostics, git, web, AST
└── .github/workflows/          # Automated Windows NSIS/MSI release workflow
```

---

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+K` | Open Command Palette |
| `` Ctrl+` `` | Toggle PTY Terminal drawer |
| `Ctrl+S` | Save active file in CodeMirror |
| `Ctrl+F` | Find in active file |
| `Ctrl+V` | Paste image into composer (Vision) |
| `Enter` / `Shift+Enter` | Send prompt / new line |

---

## License

This project is open source. See the repository for details.
