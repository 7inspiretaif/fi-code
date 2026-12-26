use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum AgentMode {
    Auto,
    Agent,
    Plan,
    Ask,
    Debug,
    Review,
}

impl Default for AgentMode {
    fn default() -> Self {
        Self::Auto
    }
}

impl AgentMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Agent => "agent",
            Self::Plan => "plan",
            Self::Ask => "ask",
            Self::Debug => "debug",
            Self::Review => "review",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "auto" => Self::Auto,
            "plan" => Self::Plan,
            "ask" => Self::Ask,
            "debug" => Self::Debug,
            "review" => Self::Review,
            _ => Self::Agent,
        }
    }

    pub fn allows_writes(&self) -> bool {
        matches!(self, Self::Agent | Self::Debug)
    }

    pub fn allows_terminal_mutations(&self) -> bool {
        matches!(self, Self::Agent | Self::Debug)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum PermissionLevel {
    AskBeforeActions,
    StandardAutonomy,
    FullWorkspaceAutonomy,
}

impl Default for PermissionLevel {
    fn default() -> Self {
        Self::StandardAutonomy
    }
}

impl PermissionLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AskBeforeActions => "ask_before_actions",
            Self::StandardAutonomy => "standard_autonomy",
            Self::FullWorkspaceAutonomy => "full_workspace_autonomy",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "ask_before_actions" => Self::AskBeforeActions,
            "full_workspace_autonomy" => Self::FullWorkspaceAutonomy,
            _ => Self::StandardAutonomy,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct GenerationParams {
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub top_k: Option<i32>,
    pub min_p: Option<f64>,
    pub repeat_penalty: Option<f64>,
    pub repeat_last_n: Option<i32>,
    pub seed: Option<i64>,
    pub num_predict: Option<i32>,
    pub stop: Option<Vec<String>>,
    pub mirostat: Option<i32>,
    pub mirostat_tau: Option<f64>,
    pub mirostat_eta: Option<f64>,
    pub typical_p: Option<f64>,
    pub presence_penalty: Option<f64>,
    pub frequency_penalty: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct ResourceParams {
    pub num_ctx: Option<i32>,
    pub num_gpu: Option<i32>,
    pub num_thread: Option<i32>,
    pub num_batch: Option<i32>,
    pub keep_alive: Option<String>,
}

fn default_true() -> bool {
    true
}

fn default_swarm_concurrency() -> usize {
    2
}

fn default_theme_mode() -> String {
    "dark".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalSettings {
    pub ollama_url: String,
    pub default_model: Option<String>,
    pub default_profile_id: Option<String>,
    pub default_permission_level: PermissionLevel,
    pub default_system_prompt: String,
    pub max_agent_iterations: usize,
    pub tool_retry_limit: usize,
    pub context_auto_summarize_threshold: f64,
    #[serde(default = "default_true")]
    pub web_browsing_enabled: bool,
    #[serde(default = "default_true")]
    pub smooth_animations: bool,
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    #[serde(default = "default_swarm_concurrency")]
    pub max_swarm_concurrency: usize,
    #[serde(default)]
    pub embedding_model: Option<String>,
    pub generation_defaults: GenerationParams,
    pub resource_defaults: ResourceParams,
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            ollama_url: "http://localhost:11434".to_string(),
            default_model: None,
            default_profile_id: Some("coding-balanced".to_string()),
            default_permission_level: PermissionLevel::StandardAutonomy,
            default_system_prompt: DEFAULT_BEHAVIORAL_PROMPT.to_string(),
            max_agent_iterations: 25,
            tool_retry_limit: 2,
            context_auto_summarize_threshold: 0.78,
            web_browsing_enabled: true,
            smooth_animations: true,
            theme_mode: default_theme_mode(),
            max_swarm_concurrency: 2,
            embedding_model: None,
            generation_defaults: GenerationParams {
                temperature: Some(0.2),
                top_p: Some(0.9),
                top_k: Some(40),
                min_p: Some(0.05),
                repeat_penalty: Some(1.1),
                repeat_last_n: Some(64),
                seed: None,
                num_predict: Some(4096),
                stop: None,
                mirostat: Some(0),
                mirostat_tau: Some(5.0),
                mirostat_eta: Some(0.1),
                typical_p: Some(1.0),
                presence_penalty: None,
                frequency_penalty: None,
            },
            resource_defaults: ResourceParams {
                num_ctx: Some(16384),
                num_gpu: None,
                num_thread: None,
                num_batch: None,
                keep_alive: Some("10m".to_string()),
            },
        }
    }
}

pub const DEFAULT_BEHAVIORAL_PROMPT: &str = "\
You are a senior software engineer collaborating inside FI Code, a local autonomous coding environment.
Be accurate, concise, and methodical:
- Inspect relevant files and project metadata before proposing or making changes.
- Verify edits by running builds, type checks, or tests whenever available.
- Never fabricate file contents, tool outputs, or test passes.
- If a tool or command fails, diagnose the root cause and clearly report what failed.";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelProfile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_builtin: bool,
    pub is_default: bool,
    pub generation_params: GenerationParams,
    pub resource_params: ResourceParams,
    pub system_prompt_suffix: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelConfig {
    pub model_name: String,
    pub profile_id: Option<String>,
    pub custom_system_prompt: Option<String>,
    pub generation_params: GenerationParams,
    pub resource_params: ResourceParams,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfigOverride {
    pub profile_id: Option<String>,
    pub custom_system_prompt: Option<String>,
    pub generation_params: GenerationParams,
    pub resource_params: ResourceParams,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConfigLayerSource {
    GlobalDefault,
    Profile,
    ModelSpecific,
    ProjectOverride,
    ConversationOverride,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectiveConfig {
    pub model_name: String,
    pub active_profile_id: Option<String>,
    pub active_profile_name: Option<String>,
    pub generation: GenerationParams,
    pub resources: ResourceParams,
    pub behavioral_system_prompt: String,
    pub sources: HashMap<String, ConfigLayerSource>,
    pub validation_errors: Vec<String>,
    pub validation_warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedConfiguration {
    pub version: String,
    pub exported_at: String,
    pub global_settings: GlobalSettings,
    pub profiles: Vec<ModelProfile>,
    pub model_configs: Vec<ModelConfig>,
}

macro_rules! merge_field {
    ($target:expr, $sources:expr, $key:expr, $val:expr, $src:expr) => {
        if let Some(v) = $val {
            $target = Some(v);
            $sources.insert($key.to_string(), $src.clone());
        }
    };
}

fn merge_generation(
    dst: &mut GenerationParams,
    src_params: &GenerationParams,
    sources: &mut HashMap<String, ConfigLayerSource>,
    layer: ConfigLayerSource,
) {
    merge_field!(dst.temperature, sources, "temperature", src_params.temperature, layer);
    merge_field!(dst.top_p, sources, "top_p", src_params.top_p, layer);
    merge_field!(dst.top_k, sources, "top_k", src_params.top_k, layer);
    merge_field!(dst.min_p, sources, "min_p", src_params.min_p, layer);
    merge_field!(dst.repeat_penalty, sources, "repeat_penalty", src_params.repeat_penalty, layer);
    merge_field!(dst.repeat_last_n, sources, "repeat_last_n", src_params.repeat_last_n, layer);
    merge_field!(dst.seed, sources, "seed", src_params.seed, layer);
    merge_field!(dst.num_predict, sources, "num_predict", src_params.num_predict, layer);
    merge_field!(dst.stop, sources, "stop", src_params.stop.clone(), layer);
    merge_field!(dst.mirostat, sources, "mirostat", src_params.mirostat, layer);
    merge_field!(dst.mirostat_tau, sources, "mirostat_tau", src_params.mirostat_tau, layer);
    merge_field!(dst.mirostat_eta, sources, "mirostat_eta", src_params.mirostat_eta, layer);
    merge_field!(dst.typical_p, sources, "typical_p", src_params.typical_p, layer);
    merge_field!(dst.presence_penalty, sources, "presence_penalty", src_params.presence_penalty, layer);
    merge_field!(dst.frequency_penalty, sources, "frequency_penalty", src_params.frequency_penalty, layer);
}

fn merge_resources(
    dst: &mut ResourceParams,
    src_params: &ResourceParams,
    sources: &mut HashMap<String, ConfigLayerSource>,
    layer: ConfigLayerSource,
) {
    merge_field!(dst.num_ctx, sources, "num_ctx", src_params.num_ctx, layer);
    merge_field!(dst.num_gpu, sources, "num_gpu", src_params.num_gpu, layer);
    merge_field!(dst.num_thread, sources, "num_thread", src_params.num_thread, layer);
    merge_field!(dst.num_batch, sources, "num_batch", src_params.num_batch, layer);
    merge_field!(dst.keep_alive, sources, "keep_alive", src_params.keep_alive.clone(), layer);
}

/// Resolves configuration across the 5 precedence layers:
/// 1. Global defaults
/// 2. Active Profile (conversation profile > project profile > model profile > global default profile)
/// 3. Model-specific settings
/// 4. Project-specific overrides
/// 5. Conversation-specific overrides
pub fn resolve_effective_config(
    model_name: &str,
    global: &GlobalSettings,
    profiles: &[ModelProfile],
    model_cfg: Option<&ModelConfig>,
    project_profile_id: Option<&str>,
    project_system_prompt: Option<&str>,
    conv_override: Option<&ConfigOverride>,
    model_max_ctx: Option<i32>,
) -> EffectiveConfig {
    let mut sources = HashMap::new();
    let mut generation = GenerationParams::default();
    let mut resources = ResourceParams::default();

    // Layer 1: Global defaults
    merge_generation(&mut generation, &global.generation_defaults, &mut sources, ConfigLayerSource::GlobalDefault);
    merge_resources(&mut resources, &global.resource_defaults, &mut sources, ConfigLayerSource::GlobalDefault);
    let mut behavioral_system_prompt = global.default_system_prompt.clone();
    sources.insert("system_prompt".to_string(), ConfigLayerSource::GlobalDefault);

    // Determine effective profile ID (highest priority profile assignment wins)
    let effective_profile_id = conv_override
        .and_then(|c| c.profile_id.as_deref())
        .or(project_profile_id)
        .or_else(|| model_cfg.and_then(|m| m.profile_id.as_deref()))
        .or(global.default_profile_id.as_deref())
        .map(|s| s.to_string());

    let active_profile = effective_profile_id
        .as_deref()
        .and_then(|pid| profiles.iter().find(|p| p.id == pid));

    // Layer 2: Profile settings
    if let Some(profile) = active_profile {
        merge_generation(&mut generation, &profile.generation_params, &mut sources, ConfigLayerSource::Profile);
        merge_resources(&mut resources, &profile.resource_params, &mut sources, ConfigLayerSource::Profile);
        if let Some(suffix) = profile.system_prompt_suffix.as_deref().filter(|s| !s.trim().is_empty()) {
            behavioral_system_prompt = format!("{behavioral_system_prompt}\n\n{suffix}");
            sources.insert("system_prompt".to_string(), ConfigLayerSource::Profile);
        }
    }

    // Layer 3: Model-specific settings
    if let Some(m) = model_cfg {
        merge_generation(&mut generation, &m.generation_params, &mut sources, ConfigLayerSource::ModelSpecific);
        merge_resources(&mut resources, &m.resource_params, &mut sources, ConfigLayerSource::ModelSpecific);
        if let Some(prompt) = m.custom_system_prompt.as_deref().filter(|s| !s.trim().is_empty()) {
            behavioral_system_prompt = prompt.to_string();
            sources.insert("system_prompt".to_string(), ConfigLayerSource::ModelSpecific);
        }
    }

    // Layer 4: Project-specific prompt override
    if let Some(prompt) = project_system_prompt.filter(|s| !s.trim().is_empty()) {
        behavioral_system_prompt = prompt.to_string();
        sources.insert("system_prompt".to_string(), ConfigLayerSource::ProjectOverride);
    }

    // Layer 5: Conversation-specific overrides
    if let Some(conv) = conv_override {
        merge_generation(&mut generation, &conv.generation_params, &mut sources, ConfigLayerSource::ConversationOverride);
        merge_resources(&mut resources, &conv.resource_params, &mut sources, ConfigLayerSource::ConversationOverride);
        if let Some(prompt) = conv.custom_system_prompt.as_deref().filter(|s| !s.trim().is_empty()) {
            behavioral_system_prompt = prompt.to_string();
            sources.insert("system_prompt".to_string(), ConfigLayerSource::ConversationOverride);
        }
    }

    let (validation_errors, validation_warnings) =
        validate_effective_params(&generation, &resources, model_max_ctx);

    EffectiveConfig {
        model_name: model_name.to_string(),
        active_profile_id: active_profile.map(|p| p.id.clone()),
        active_profile_name: active_profile.map(|p| p.name.clone()),
        generation,
        resources,
        behavioral_system_prompt,
        sources,
        validation_errors,
        validation_warnings,
    }
}

pub fn validate_effective_params(
    gen: &GenerationParams,
    res: &ResourceParams,
    model_max_ctx: Option<i32>,
) -> (Vec<String>, Vec<String>) {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    if let Some(t) = gen.temperature {
        if !(0.0..=2.0).contains(&t) {
            errors.push(format!("temperature ({t}) must be between 0.0 and 2.0"));
        }
    }
    if let Some(tp) = gen.top_p {
        if !(0.0..=1.0).contains(&tp) || tp == 0.0 {
            errors.push(format!("top_p ({tp}) must be in (0.0, 1.0]"));
        }
    }
    if let Some(tk) = gen.top_k {
        if tk < 0 {
            errors.push(format!("top_k ({tk}) must be >= 0"));
        }
    }
    if let Some(mp) = gen.min_p {
        if !(0.0..=1.0).contains(&mp) {
            errors.push(format!("min_p ({mp}) must be between 0.0 and 1.0"));
        }
    }
    if let Some(rp) = gen.repeat_penalty {
        if rp < 0.0 || rp > 3.0 {
            errors.push(format!("repeat_penalty ({rp}) must be between 0.0 and 3.0"));
        }
    }
    if let Some(rln) = gen.repeat_last_n {
        if rln < -1 {
            errors.push(format!("repeat_last_n ({rln}) must be >= -1"));
        }
    }
    if let Some(np) = gen.num_predict {
        if np < -2 || np == 0 {
            errors.push(format!("num_predict ({np}) must be -1 (infinite), -2 (fill ctx), or > 0"));
        }
    }
    if let Some(m) = gen.mirostat {
        if !(0..=2).contains(&m) {
            errors.push(format!("mirostat ({m}) must be 0 (disabled), 1, or 2"));
        }
        if m > 0 && gen.temperature.is_some() {
            warnings.push("Mirostat overrides top_p/top_k sampling behavior when enabled.".to_string());
        }
    }
    if let Some(typical) = gen.typical_p {
        if !(0.0..=1.0).contains(&typical) {
            errors.push(format!("typical_p ({typical}) must be between 0.0 and 1.0"));
        }
    }
    if let Some(ctx) = res.num_ctx {
        if ctx < 512 {
            errors.push(format!("num_ctx ({ctx}) must be at least 512 tokens"));
        }
        if let Some(max_c) = model_max_ctx {
            if ctx > max_c {
                errors.push(format!(
                    "num_ctx ({ctx}) exceeds model's maximum context length ({max_c})"
                ));
            }
        }
    }
    if let Some(ng) = res.num_gpu {
        if ng < -1 {
            errors.push(format!("num_gpu ({ng}) must be >= -1"));
        }
    }
    if let Some(nt) = res.num_thread {
        if nt <= 0 {
            errors.push(format!("num_thread ({nt}) must be > 0"));
        }
    }
    if let Some(nb) = res.num_batch {
        if nb <= 0 {
            errors.push(format!("num_batch ({nb}) must be > 0"));
        }
    }

    (errors, warnings)
}

pub fn builtin_profiles(now: &str) -> Vec<ModelProfile> {
    vec![
        ModelProfile {
            id: "coding-balanced".to_string(),
            name: "Coding Balanced".to_string(),
            description: "Reliable deterministic coding with balanced context window (16k).".to_string(),
            is_builtin: true,
            is_default: true,
            generation_params: GenerationParams {
                temperature: Some(0.2),
                top_p: Some(0.9),
                top_k: Some(40),
                min_p: Some(0.05),
                repeat_penalty: Some(1.1),
                num_predict: Some(4096),
                ..Default::default()
            },
            resource_params: ResourceParams {
                num_ctx: Some(16384),
                keep_alive: Some("10m".to_string()),
                ..Default::default()
            },
            system_prompt_suffix: None,
            created_at: now.to_string(),
            updated_at: now.to_string(),
        },
        ModelProfile {
            id: "deep-reasoning".to_string(),
            name: "Deep Reasoning".to_string(),
            description: "Extended context (32k) and higher token budget for architecture and debugging.".to_string(),
            is_builtin: true,
            is_default: false,
            generation_params: GenerationParams {
                temperature: Some(0.15),
                top_p: Some(0.95),
                top_k: Some(50),
                min_p: Some(0.02),
                repeat_penalty: Some(1.05),
                num_predict: Some(8192),
                ..Default::default()
            },
            resource_params: ResourceParams {
                num_ctx: Some(32768),
                keep_alive: Some("15m".to_string()),
                ..Default::default()
            },
            system_prompt_suffix: Some("Think carefully through edge cases, types, and failure modes before answering.".to_string()),
            created_at: now.to_string(),
            updated_at: now.to_string(),
        },
        ModelProfile {
            id: "fast-response".to_string(),
            name: "Fast Response".to_string(),
            description: "Lower context (8k) and tighter output cap for snappy edits and Q&A.".to_string(),
            is_builtin: true,
            is_default: false,
            generation_params: GenerationParams {
                temperature: Some(0.1),
                top_p: Some(0.85),
                top_k: Some(25),
                repeat_penalty: Some(1.1),
                num_predict: Some(2048),
                ..Default::default()
            },
            resource_params: ResourceParams {
                num_ctx: Some(8192),
                keep_alive: Some("10m".to_string()),
                ..Default::default()
            },
            system_prompt_suffix: Some("Keep responses brief and direct.".to_string()),
            created_at: now.to_string(),
            updated_at: now.to_string(),
        },
        ModelProfile {
            id: "creative-coding".to_string(),
            name: "Creative Coding".to_string(),
            description: "Higher temperature for UI exploration, naming, and brainstorming.".to_string(),
            is_builtin: true,
            is_default: false,
            generation_params: GenerationParams {
                temperature: Some(0.65),
                top_p: Some(0.95),
                top_k: Some(60),
                min_p: Some(0.05),
                repeat_penalty: Some(1.08),
                num_predict: Some(4096),
                ..Default::default()
            },
            resource_params: ResourceParams {
                num_ctx: Some(16384),
                keep_alive: Some("10m".to_string()),
                ..Default::default()
            },
            system_prompt_suffix: None,
            created_at: now.to_string(),
            updated_at: now.to_string(),
        },
        ModelProfile {
            id: "low-memory".to_string(),
            name: "Low Memory".to_string(),
            description: "Compact 4096-token context and shorter keep-alive for constrained VRAM/RAM.".to_string(),
            is_builtin: true,
            is_default: false,
            generation_params: GenerationParams {
                temperature: Some(0.2),
                top_p: Some(0.9),
                top_k: Some(40),
                repeat_penalty: Some(1.1),
                num_predict: Some(2048),
                ..Default::default()
            },
            resource_params: ResourceParams {
                num_ctx: Some(4096),
                num_batch: Some(256),
                keep_alive: Some("2m".to_string()),
                ..Default::default()
            },
            system_prompt_suffix: None,
            created_at: now.to_string(),
            updated_at: now.to_string(),
        },
    ]
}
