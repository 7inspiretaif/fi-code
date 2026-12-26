#[cfg(test)]
mod unit_tests {
    use crate::agent::permissions::{
        evaluate_plugin_tool_permission, evaluate_tool_permission, PermissionDecision,
    };
    use crate::agent::planner::{heuristic_classify_mode, parse_fallback_tool_calls};
    use crate::agent::swarm::{
        compute_isolated_diff, merge_worker_changes_to_workspace, parse_worker_specs_json,
    };
    use crate::ai::ollama::OllamaClient;
    use crate::config::{
        resolve_effective_config, AgentMode, ConfigLayerSource, ConfigOverride, GenerationParams,
        GlobalSettings, ModelConfig, PermissionLevel, ResourceParams,
    };
    use crate::database::{
        Database, MessageRecord, SwarmMessageRecord, SwarmSessionRecord, SwarmWorkerRecord,
    };
    use crate::plugins::{
        collect_active_plugin_tools, collect_active_skill_prompts, discover_plugins,
    };
    use crate::project::resolve_workspace_path;
    use crate::tools::code_intelligence::tool_find_symbol;
    use crate::tools::filesystem::{tool_create_file, tool_edit_file, tool_read_file};
    use crate::tools::pty::{detect_available_shells, strip_ansi_codes, PtySessionManager};
    use crate::tools::registry::ToolRegistry;
    use crate::tools::web::{extract_readable_html, parse_ddg_html, validate_fetch_url};
    use serde_json::json;

    #[test]
    fn test_sqlite_seeding_and_conversation_flow() {
        let db = Database::open_in_memory().expect("open in-memory db");
        let profiles = db.list_profiles().expect("list profiles");
        assert!(profiles.len() >= 5);
        assert!(profiles.iter().any(|p| p.id == "coding-balanced" && p.is_default));

        let proj = db
            .upsert_project("C:/tmp/sample", Some("Rust (Cargo)".to_string()))
            .expect("upsert project");
        let conv = db
            .create_conversation(
                Some(proj.id.clone()),
                Some("Test Task".to_string()),
                Some("qwen3.5:4b".to_string()),
                AgentMode::Agent,
                PermissionLevel::StandardAutonomy,
            )
            .expect("create conv");

        db.add_message(&MessageRecord {
            id: "m1".to_string(),
            conversation_id: conv.id.clone(),
            role: "user".to_string(),
            content: "Hello".to_string(),
            thinking: None,
            tool_calls_json: None,
            tool_call_id: None,
            tool_name: None,
            attachments_json: None,
            metadata_json: None,
            created_at: "2026-01-01T00:00:00Z".to_string(),
        })
        .expect("add msg");

        let msgs = db.list_messages(&conv.id).expect("list msgs");
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].content, "Hello");
    }

    #[test]
    fn test_config_precedence_and_validation() {
        let db = Database::open_in_memory().unwrap();
        let global = GlobalSettings::default();
        let profiles = db.list_profiles().unwrap();
        let model_cfg = ModelConfig {
            model_name: "qwen3.5:4b".to_string(),
            profile_id: Some("deep-reasoning".to_string()),
            custom_system_prompt: None,
            generation_params: GenerationParams {
                temperature: Some(0.35),
                ..Default::default()
            },
            resource_params: ResourceParams::default(),
            updated_at: String::new(),
        };
        let conv_ov = ConfigOverride {
            profile_id: None,
            custom_system_prompt: Some("Concise answers only".to_string()),
            generation_params: GenerationParams {
                temperature: Some(0.05),
                ..Default::default()
            },
            resource_params: ResourceParams {
                num_ctx: Some(8192),
                ..Default::default()
            },
        };

        let eff = resolve_effective_config(
            "qwen3.5:4b",
            &global,
            &profiles,
            Some(&model_cfg),
            None,
            None,
            Some(&conv_ov),
            Some(32768),
        );

        assert_eq!(eff.generation.temperature, Some(0.05));
        assert_eq!(
            eff.sources.get("temperature"),
            Some(&ConfigLayerSource::ConversationOverride)
        );
        assert_eq!(eff.resources.num_ctx, Some(8192));
        assert_eq!(eff.active_profile_id.as_deref(), Some("deep-reasoning"));
        assert!(eff.validation_errors.is_empty());

        // Validation must catch out-of-range context length
        let bad_ov = ConfigOverride {
            resource_params: ResourceParams {
                num_ctx: Some(65536),
                ..Default::default()
            },
            ..Default::default()
        };
        let bad_eff = resolve_effective_config(
            "qwen3.5:4b",
            &global,
            &profiles,
            None,
            None,
            None,
            Some(&bad_ov),
            Some(32768),
        );
        assert!(!bad_eff.validation_errors.is_empty());
        assert!(OllamaClient::build_ollama_options(&bad_eff).is_err());
    }

    #[test]
    fn test_permissions_and_mode_enforcement() {
        // Plan mode denies writes
        let dec = evaluate_tool_permission(
            "edit_file",
            &json!({"path": "src/main.rs"}),
            &AgentMode::Plan,
            &PermissionLevel::FullWorkspaceAutonomy,
            true,
        );
        assert!(matches!(dec, PermissionDecision::Deny { .. }));

        // delete_file always requires approval even in FullWorkspaceAutonomy
        let del_dec = evaluate_tool_permission(
            "delete_file",
            &json!({"path": "src/old.rs"}),
            &AgentMode::Agent,
            &PermissionLevel::FullWorkspaceAutonomy,
            true,
        );
        assert!(matches!(del_dec, PermissionDecision::RequireApproval { .. }));

        // Dangerous shell command always requires approval
        let cmd_dec = evaluate_tool_permission(
            "execute_command",
            &json!({"command": "rm -rf /"}),
            &AgentMode::Agent,
            &PermissionLevel::FullWorkspaceAutonomy,
            false,
        );
        assert!(matches!(cmd_dec, PermissionDecision::RequireApproval { .. }));
    }

    #[test]
    fn test_fallback_tool_call_parser() {
        let text = r#"
I will read the Cargo.toml file first.
<tool_call>
{"name": "read_file", "arguments": {"path": "Cargo.toml"}}
</tool_call>
"#;
        let (calls, errs) = parse_fallback_tool_calls(text);
        assert!(errs.is_empty());
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].function.name, "read_file");

        let reg = ToolRegistry::new();
        assert!(reg
            .validate_call(&calls[0].function.name, &calls[0].function.arguments)
            .is_ok());

        let bad_text = r#"<tool_call>{bad json}</tool_call>"#;
        let (bad_calls, bad_errs) = parse_fallback_tool_calls(bad_text);
        assert!(bad_calls.is_empty());
        assert_eq!(bad_errs.len(), 1);
    }

    #[test]
    fn test_workspace_sandbox_and_tools_and_treesitter() {
        let tmp = std::env::temp_dir().join(format!("fi_code_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();

        // Reject traversal outside workspace
        let escape = resolve_workspace_path(&tmp, "../outside.txt");
        assert!(escape.is_err());

        // Create, edit, read, and find symbol via tree-sitter
        tool_create_file(
            &tmp,
            &json!({
                "path": "src/demo.rs",
                "content": "pub fn compute_sum(a: i32, b: i32) -> i32 {\n    a + b\n}\n"
            }),
        )
        .unwrap();

        tool_edit_file(
            &tmp,
            &json!({
                "path": "src/demo.rs",
                "old_text": "a + b",
                "new_text": "a.saturating_add(b)"
            }),
        )
        .unwrap();

        let read = tool_read_file(&tmp, &json!({ "path": "src/demo.rs" })).unwrap();
        assert!(read["content"]
            .as_str()
            .unwrap()
            .contains("saturating_add"));

        let syms = tool_find_symbol(&tmp, &json!({ "symbol": "compute_sum" })).unwrap();
        let defs = syms["definitions"].as_array().unwrap();
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0]["name"], "compute_sum");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_auto_mode_classification() {
        assert_eq!(
            heuristic_classify_mode("tolong review kode di git diff untuk bug keamanan", true)
                .map(|r| r.mode),
            Some(AgentMode::Review)
        );
        assert_eq!(
            heuristic_classify_mode("buatkan rencana arsitektur tanpa mengubah file", true)
                .map(|r| r.mode),
            Some(AgentMode::Plan)
        );
        assert_eq!(
            heuristic_classify_mode("kenapa cargo test gagal dengan error E0308?", true)
                .map(|r| r.mode),
            Some(AgentMode::Debug)
        );
        assert_eq!(
            heuristic_classify_mode("apa itu tokio::select dan bagaimana cara kerjanya?", true)
                .map(|r| r.mode),
            Some(AgentMode::Ask)
        );
        assert_eq!(
            heuristic_classify_mode("tambahkan fitur dark mode toggle di navbar", true)
                .map(|r| r.mode),
            Some(AgentMode::Agent)
        );
        // Without workspace open, read-only question resolves to Ask
        assert_eq!(
            heuristic_classify_mode("cari tahu dokumentasi tauri 2", false).map(|r| r.mode),
            Some(AgentMode::Ask)
        );
    }

    #[test]
    fn test_web_browsing_parsers_and_security() {
        assert!(validate_fetch_url("https://docs.rs/tokio").is_ok());
        assert!(validate_fetch_url("ftp://example.com").is_err());
        assert!(validate_fetch_url("http://169.254.169.254/latest/meta-data").is_err());

        let sample_ddg = r#"
            <div class="result results_links">
                <a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fdocs.rs%2Ftauri">Tauri Docs</a>
                <a class="result__snippet">Official Rust Tauri documentation &amp; guides.</a>
            </div>
        "#;
        let parsed = parse_ddg_html(sample_ddg, 5);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0]["url"], "https://docs.rs/tauri");
        assert_eq!(parsed[0]["title"], "Tauri Docs");

        let sample_html = r#"
            <html>
              <head><title>Sample &amp; Page</title><script>alert(1)</script></head>
              <body>
                <h1>Hello World</h1>
                <p>Clean &lt;content&gt; here.</p>
                <a href="https://example.com/guide">Read Guide</a>
              </body>
            </html>
        "#;
        let (title, text, links) = extract_readable_html(sample_html);
        assert_eq!(title, "Sample & Page");
        assert!(text.contains("Hello World"));
        assert!(text.contains("Clean <content> here."));
        assert!(!text.contains("alert(1)"));
        assert_eq!(links.len(), 1);
        assert_eq!(links[0]["url"], "https://example.com/guide");
    }

    #[test]
    fn test_plugin_discovery_permissions_and_lifecycle() {
        let db = Database::open_in_memory().unwrap();
        let tmp = std::env::temp_dir().join(format!("fi_plugin_test_{}", uuid::Uuid::new_v4()));
        let plug_dir = tmp.join(".ficode").join("plugins").join("lint-helper");
        std::fs::create_dir_all(&plug_dir).unwrap();

        std::fs::write(
            plug_dir.join("plugin.json"),
            r#"{
              "id": "lint-helper",
              "name": "Lint Helper",
              "version": "1.0.0",
              "description": "Custom linter and rules",
              "kind": "hybrid",
              "tools": [
                {
                  "name": "run_custom_lint",
                  "description": "Run project linter",
                  "mutating": false,
                  "parameters": {
                    "type": "object",
                    "properties": { "target": { "type": "string" } },
                    "required": ["target"]
                  },
                  "cli_command": "echo"
                },
                {
                  "name": "format_custom",
                  "description": "Mutating formatter",
                  "mutating": true,
                  "parameters": { "type": "object", "properties": {}, "required": [] },
                  "cli_command": "echo"
                }
              ],
              "skills": ["SKILL.md"]
            }"#,
        )
        .unwrap();
        std::fs::write(plug_dir.join("SKILL.md"), "Always run lint before finishing.").unwrap();

        let plugins = discover_plugins(&db, Some(&tmp), Some("proj-1")).unwrap();
        assert_eq!(plugins.len(), 1);
        assert_eq!(plugins[0].id, "lint-helper");
        assert!(plugins[0].effective_enabled);
        assert_eq!(plugins[0].skill_docs.len(), 1);

        let active_tools = collect_active_plugin_tools(&db, Some(&tmp), Some("proj-1"));
        assert_eq!(active_tools.len(), 2);

        let reg = ToolRegistry::new();
        assert!(reg
            .validate_call_with_plugins("run_custom_lint", &json!({"target": "src"}), &active_tools)
            .is_ok());
        assert!(reg
            .validate_call_with_plugins("run_custom_lint", &json!({}), &active_tools)
            .is_err());

        // Permission enforcement for plugin tools
        assert!(matches!(
            evaluate_plugin_tool_permission(
                "format_custom",
                "lint-helper",
                true,
                &AgentMode::Plan,
                &PermissionLevel::FullWorkspaceAutonomy
            ),
            PermissionDecision::Deny { .. }
        ));
        assert!(matches!(
            evaluate_plugin_tool_permission(
                "format_custom",
                "lint-helper",
                true,
                &AgentMode::Agent,
                &PermissionLevel::StandardAutonomy
            ),
            PermissionDecision::RequireApproval { .. }
        ));

        // Disable plugin per-project
        db.set_plugin_state("lint-helper", "proj-1", false, &plug_dir.to_string_lossy())
            .unwrap();
        let active_after = collect_active_plugin_tools(&db, Some(&tmp), Some("proj-1"));
        assert!(active_after.is_empty());
        let skills_after = collect_active_skill_prompts(&db, Some(&tmp), Some("proj-1"));
        assert!(skills_after.is_empty());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_swarm_db_diff_and_merge() {
        let db = Database::open_in_memory().unwrap();
        let now = "2026-01-01T00:00:00Z".to_string();

        let specs = parse_worker_specs_json(
            "Here is the plan:\n```json\n[{\"name\":\"r1\",\"role\":\"researcher\",\"task_prompt\":\"Analyze\"},{\"name\":\"c1\",\"role\":\"coder\",\"task_prompt\":\"Code\"}]\n```",
        )
        .unwrap();
        assert_eq!(specs.len(), 2);
        assert_eq!(specs[1].role, "coder");

        let main_ws = std::env::temp_dir().join(format!("fi_swarm_main_{}", uuid::Uuid::new_v4()));
        let worker_ws =
            std::env::temp_dir().join(format!("fi_swarm_worker_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(main_ws.join("src")).unwrap();
        std::fs::create_dir_all(worker_ws.join("src")).unwrap();

        std::fs::write(main_ws.join("src/lib.rs"), "pub fn v() -> i32 { 1 }\n").unwrap();
        std::fs::write(worker_ws.join("src/lib.rs"), "pub fn v() -> i32 { 42 }\n").unwrap();
        std::fs::write(worker_ws.join("src/new_mod.rs"), "pub fn hi() {}\n").unwrap();

        let diff = compute_isolated_diff(&main_ws, &worker_ws).unwrap();
        assert!(diff.contains("-pub fn v() -> i32 { 1 }"));
        assert!(diff.contains("+pub fn v() -> i32 { 42 }"));
        assert!(diff.contains("+pub fn hi() {}"));

        db.create_swarm_session(&SwarmSessionRecord {
            id: "s1".into(),
            conversation_id: None,
            project_id: None,
            goal: "Update lib".into(),
            coordinator_model: "test-model".into(),
            status: "running".into(),
            max_concurrency: 2,
            summary: None,
            created_at: now.clone(),
            updated_at: now.clone(),
        })
        .unwrap();

        db.upsert_swarm_worker(&SwarmWorkerRecord {
            id: "w1".into(),
            session_id: "s1".into(),
            name: "coder-1".into(),
            role: "coder".into(),
            model: "test-model".into(),
            task_prompt: "Edit lib.rs".into(),
            workspace_mode: "isolated_staging".into(),
            work_dir: worker_ws.to_string_lossy().to_string(),
            branch_name: None,
            status: "completed".into(),
            result_summary: Some("Updated v() to 42".into()),
            diff_preview: Some(diff),
            merged: false,
            error: None,
            created_at: now.clone(),
            updated_at: now.clone(),
        })
        .unwrap();

        db.add_swarm_message(&SwarmMessageRecord {
            id: "m1".into(),
            session_id: "s1".into(),
            sender: "coder-1".into(),
            recipient: Some("coordinator".into()),
            content: "Done".into(),
            kind: "finding".into(),
            created_at: now,
        })
        .unwrap();

        let merged = merge_worker_changes_to_workspace(&db, &main_ws, "w1", None).unwrap();
        assert_eq!(merged.len(), 2);
        assert_eq!(
            std::fs::read_to_string(main_ws.join("src/lib.rs")).unwrap(),
            "pub fn v() -> i32 { 42 }\n"
        );
        assert!(main_ws.join("src/new_mod.rs").is_file());
        assert!(db.get_swarm_worker("w1").unwrap().unwrap().merged);
        assert_eq!(db.list_swarm_messages("s1").unwrap().len(), 2);

        let _ = std::fs::remove_dir_all(&main_ws);
        let _ = std::fs::remove_dir_all(&worker_ws);
    }

    #[test]
    fn test_pty_ansi_strip_shells_and_tool_validation() {
        let raw = "\x1b[31merror[E0308]\x1b[0m: mismatched types\r\n\x1b]0;PowerShell\x07PS C:\\proj> ";
        let clean = strip_ansi_codes(raw);
        assert_eq!(clean, "error[E0308]: mismatched types\nPS C:\\proj> ");

        let shells = detect_available_shells();
        assert!(!shells.is_empty());

        let reg = ToolRegistry::new();
        assert!(reg
            .validate_call("read_active_terminal", &json!({ "tail_lines": 50 }))
            .is_ok());

        let mgr = PtySessionManager::default();
        assert!(mgr.read_clean_buffer(None, 50).is_err());
    }

    #[test]
    fn test_checkpoint_snapshot_and_restore() {
        use crate::agent::checkpoints::{
            compute_checkpoint_diff, restore_checkpoint_files, snapshot_before_tool,
        };
        let db = Database::open_in_memory().unwrap();
        let tmp = std::env::temp_dir().join(format!("fi_cp_test_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp).unwrap();

        let existing = tmp.join("a.txt");
        let deleted = tmp.join("b.txt");
        std::fs::write(&existing, "original A").unwrap();
        std::fs::write(&deleted, "original B").unwrap();

        let conv = db
            .create_conversation(
                None,
                Some("CP".into()),
                None,
                AgentMode::Agent,
                PermissionLevel::FullWorkspaceAutonomy,
            )
            .unwrap();
        db.create_checkpoint("cp1", &conv.id, None, "turn 1").unwrap();

        // Snapshot before mutations
        snapshot_before_tool(&db, "cp1", &tmp, "write_file", &json!({ "path": "a.txt" }));
        snapshot_before_tool(&db, "cp1", &tmp, "delete_file", &json!({ "path": "b.txt" }));
        snapshot_before_tool(&db, "cp1", &tmp, "create_file", &json!({ "path": "c.txt" }));

        // Mutate files
        std::fs::write(&existing, "modified A").unwrap();
        std::fs::remove_file(&deleted).unwrap();
        std::fs::write(tmp.join("c.txt"), "new C").unwrap();

        let diff = compute_checkpoint_diff(&db, &tmp, "cp1").unwrap();
        assert!(!diff.is_empty());

        let restored = restore_checkpoint_files(&db, &tmp, "cp1").unwrap();
        assert!(restored.len() >= 3);
        assert_eq!(std::fs::read_to_string(&existing).unwrap(), "original A");
        assert_eq!(std::fs::read_to_string(&deleted).unwrap(), "original B");
        assert!(!tmp.join("c.txt").exists());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_rag_chunking_and_cosine_ranking() {
        use crate::database::CodeChunkRecord;
        use crate::project::rag::{chunk_text, cosine_similarity, rank_chunks};

        let sample = (1..=100)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let chunks = chunk_text(&sample, 40, 10);
        assert!(chunks.len() >= 3);
        assert_eq!(chunks[0].0, 1);
        assert_eq!(chunks[0].1, 40);

        assert!((cosine_similarity(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-5);
        assert!(cosine_similarity(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-5);

        let records = vec![
            CodeChunkRecord {
                id: "1".into(),
                project_id: "p1".into(),
                rel_path: "src/auth.rs".into(),
                start_line: 1,
                end_line: 10,
                content: "fn verify_token() {}".into(),
                file_hash: "h1".into(),
                embedding: Some(vec![0.9, 0.1]),
                model_name: Some("nomic-embed-text".into()),
                updated_at: String::new(),
            },
            CodeChunkRecord {
                id: "2".into(),
                project_id: "p1".into(),
                rel_path: "src/ui.rs".into(),
                start_line: 1,
                end_line: 10,
                content: "fn render_button() {}".into(),
                file_hash: "h2".into(),
                embedding: Some(vec![0.0, 1.0]),
                model_name: Some("nomic-embed-text".into()),
                updated_at: String::new(),
            },
        ];

        // Embedding cosine ranking
        let ranked = rank_chunks(&records, "auth", Some(&[1.0, 0.0]), 2);
        assert_eq!(ranked[0].rel_path, "src/auth.rs");

        // Keyword fallback ranking
        let kw = rank_chunks(&records, "render button", None, 2);
        assert_eq!(kw[0].rel_path, "src/ui.rs");
    }

    #[test]
    fn test_vision_message_mapping() {
        use crate::agent::context::{extract_images_from_attachments, messages_to_ollama};

        let raw = r#"{"files":["src/app.rs"],"images":["data:image/png;base64,iVBORw0KGgo="]}"#;
        let imgs = extract_images_from_attachments(Some(raw)).unwrap();
        assert_eq!(imgs, vec!["iVBORw0KGgo="]);

        // Legacy array format returns None without panicking
        assert!(extract_images_from_attachments(Some(r#"["a.rs"]"#)).is_none());

        let history = vec![MessageRecord {
            id: "u1".into(),
            conversation_id: "c1".into(),
            role: "user".into(),
            content: "Describe this screenshot".into(),
            thinking: None,
            tool_calls_json: None,
            tool_call_id: None,
            tool_name: None,
            attachments_json: Some(raw.into()),
            metadata_json: None,
            created_at: String::new(),
        }];
        let ollama_msgs = messages_to_ollama("sys", &history, true);
        assert_eq!(ollama_msgs.len(), 2);
        assert_eq!(
            ollama_msgs[1].images.as_deref(),
            Some(&["iVBORw0KGgo=".to_string()][..])
        );
    }

    #[test]
    fn test_diagnostics_and_test_parsers() {
        use crate::tools::diagnostics::{parse_diagnostics_output, parse_test_output};

        let sample_diag = "\
error[E0308]: mismatched types
 --> src/main.rs:12:5
src/App.tsx(42,10): error TS2322: Type 'string' is not assignable to type 'number'.
";
        let diags = parse_diagnostics_output(sample_diag, Some("src-tauri"));
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].file, "src-tauri/src/main.rs");
        assert_eq!(diags[0].line, 12);
        assert_eq!(diags[0].code.as_deref(), Some("E0308"));
        assert_eq!(diags[1].file, "src/App.tsx");
        assert_eq!(diags[1].line, 42);
        assert_eq!(diags[1].source, "tsc");

        let sample_tests = "\
test unit_tests::test_ok ... ok
test unit_tests::test_bad ... FAILED
test unit_tests::test_skip ... ignored
";
        let parsed = parse_test_output(sample_tests);
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0].status, "passed");
        assert_eq!(parsed[1].status, "failed");
        assert_eq!(parsed[2].status, "ignored");
    }
}
