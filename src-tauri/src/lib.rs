pub mod agent;
pub mod ai;
pub mod commands;
pub mod config;
pub mod database;
pub mod error;
pub mod plugins;
pub mod project;
pub mod tools;

#[cfg(test)]
mod tests;

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "fi_code_lib=info".into()),
        )
        .init();

    let state = AppState::new().expect("Failed to initialize FI Code application state");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::check_ollama_connection,
            commands::list_installed_models,
            commands::show_model_details,
            commands::list_running_models,
            commands::unload_model,
            commands::delete_model,
            commands::browse_ollama_library,
            commands::pull_model,
            commands::cancel_pull,
            commands::get_global_settings,
            commands::save_global_settings,
            commands::list_model_profiles,
            commands::save_model_profile,
            commands::delete_model_profile,
            commands::set_default_profile,
            commands::get_model_config,
            commands::list_model_configs,
            commands::save_model_config,
            commands::compute_effective_config,
            commands::export_configuration,
            commands::import_configuration,
            commands::open_workspace,
            commands::list_recent_projects,
            commands::update_project_settings,
            commands::get_workspace_tree,
            commands::read_workspace_file,
            commands::get_workspace_git_status,
            commands::get_workspace_git_diff,
            commands::run_workspace_command,
            commands::create_conversation,
            commands::list_conversations,
            commands::get_conversation_detail,
            commands::update_conversation_settings,
            commands::delete_conversation,
            commands::send_agent_message,
            commands::cancel_agent_run,
            commands::respond_tool_approval,
            commands::web_search_direct,
            commands::fetch_webpage_direct,
            commands::list_plugins,
            commands::set_plugin_enabled,
            commands::install_plugin,
            commands::uninstall_plugin_cmd,
            commands::sync_plugin_mcp_tools,
            commands::start_swarm,
            commands::list_swarm_sessions,
            commands::get_swarm_detail,
            commands::pause_swarm,
            commands::cancel_swarm,
            commands::cancel_swarm_worker,
            commands::post_swarm_message,
            commands::merge_swarm_worker,
            commands::discard_swarm_worker,
            commands::list_available_shells,
            commands::spawn_pty_session,
            commands::set_active_pty_session,
            commands::write_pty_session,
            commands::resize_pty_session,
            commands::close_pty_session,
            commands::read_pty_output,
            commands::write_workspace_file,
            commands::list_checkpoints,
            commands::get_checkpoint_diff,
            commands::restore_checkpoint,
            commands::index_workspace_rag,
            commands::get_rag_status,
            commands::semantic_search_direct,
            commands::list_workspace_symbols,
            commands::run_workspace_diagnostics,
            commands::run_workspace_tests,
        ])
        .run(tauri::generate_context!())
        .expect("error while running FI Code desktop application");
}
