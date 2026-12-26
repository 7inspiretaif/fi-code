use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelCapabilities {
    pub chat: bool,
    pub coding: bool,
    pub vision: bool,
    pub native_tools: bool,
    pub thinking: bool,
    pub streaming: bool,
    pub embedding: bool,
    pub raw_capabilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ModelDetails {
    pub parent_model: Option<String>,
    pub format: Option<String>,
    pub family: Option<String>,
    pub families: Option<Vec<String>>,
    pub parameter_size: Option<String>,
    pub quantization_level: Option<String>,
    pub context_length: Option<i32>,
    pub embedding_length: Option<i32>,
    pub runner: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstalledModel {
    pub name: String,
    pub model: String,
    pub modified_at: Option<String>,
    pub size: u64,
    pub digest: Option<String>,
    pub details: ModelDetails,
    pub capabilities: ModelCapabilities,
    pub supported_parameters: Vec<String>,
    pub is_loaded: bool,
    pub size_vram: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelShowDetails {
    pub name: String,
    pub modelfile: Option<String>,
    pub parameters: Option<String>,
    pub template: Option<String>,
    pub details: ModelDetails,
    pub capabilities: ModelCapabilities,
    pub default_options: Vec<(String, String)>,
    pub supported_parameters: Vec<String>,
    pub context_length: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningModelInfo {
    pub name: String,
    pub model: String,
    pub size: u64,
    pub size_vram: u64,
    pub expires_at: Option<String>,
    pub context_length: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OllamaConnectionStatus {
    pub connected: bool,
    pub installed: bool,
    pub url: String,
    pub version: Option<String>,
    pub model_count: usize,
    pub loaded_models: Vec<RunningModelInfo>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryModelEntry {
    pub name: String,
    pub description: String,
    pub pulls: Option<String>,
    pub tags: Vec<String>,
    pub capabilities: Vec<String>,
    pub updated: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PullProgressEvent {
    pub model: String,
    pub status: String,
    pub digest: Option<String>,
    pub total: Option<u64>,
    pub completed: Option<u64>,
    pub speed_bytes_per_sec: Option<f64>,
    pub percent: Option<f64>,
    pub done: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OllamaToolFunctionCall {
    pub name: String,
    pub arguments: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OllamaToolCall {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(rename = "type", default)]
    pub call_type: Option<String>,
    pub function: OllamaToolFunctionCall,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OllamaChatMessage {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<OllamaToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
}

/// All Ollama generation/resource options accepted by `/api/chat` `options` object.
/// Note: Ollama does not expose per-request `num_parallel` (server-level env `OLLAMA_NUM_PARALLEL`),
/// so we do not send unsupported fields silently.
pub const OLLAMA_SUPPORTED_OPTIONS: &[&str] = &[
    "temperature",
    "top_p",
    "top_k",
    "min_p",
    "repeat_penalty",
    "repeat_last_n",
    "seed",
    "num_predict",
    "stop",
    "mirostat",
    "mirostat_tau",
    "mirostat_eta",
    "typical_p",
    "presence_penalty",
    "frequency_penalty",
    "num_ctx",
    "num_gpu",
    "num_thread",
    "num_batch",
];

pub fn detect_capabilities(
    name: &str,
    raw_caps: &[String],
    details: &ModelDetails,
    template: Option<&str>,
) -> ModelCapabilities {
    let lower_name = name.to_lowercase();
    let lower_family = details
        .family
        .as_deref()
        .unwrap_or("")
        .to_lowercase();
    let lower_template = template.unwrap_or("").to_lowercase();

    let has_cap = |needle: &str| raw_caps.iter().any(|c| c.eq_ignore_ascii_case(needle));

    let embedding = has_cap("embedding")
        || lower_name.contains("embed")
        || lower_name.contains("minilm")
        || lower_name.contains("bge-");

    let is_embedding_only = embedding && !has_cap("completion") && !has_cap("chat");

    let native_tools = has_cap("tools")
        || lower_template.contains(".tools")
        || lower_template.contains("<tool_call>");

    let vision = has_cap("vision")
        || details
            .families
            .as_ref()
            .map(|f| f.iter().any(|x| x.to_lowercase().contains("clip") || x.to_lowercase().contains("vision")))
            .unwrap_or(false)
        || lower_name.contains("vl")
        || lower_name.contains("vision");

    let thinking = has_cap("thinking")
        || lower_name.contains("r1")
        || lower_name.contains("qwq")
        || lower_name.contains("thinking");

    let coding = !is_embedding_only
        && (lower_name.contains("coder")
            || lower_name.contains("code")
            || lower_name.contains("qwen")
            || lower_name.contains("deepseek")
            || lower_name.contains("devstral")
            || lower_name.contains("codestral")
            || lower_name.contains("llama")
            || lower_family.contains("qwen")
            || native_tools);

    ModelCapabilities {
        chat: !is_embedding_only,
        coding,
        vision,
        native_tools,
        thinking,
        streaming: !is_embedding_only,
        embedding,
        raw_capabilities: raw_caps.to_vec(),
    }
}

pub fn parse_modelfile_options(params_text: Option<&str>) -> Vec<(String, String)> {
    let Some(text) = params_text else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            let mut parts = trimmed.splitn(2, char::is_whitespace);
            let k = parts.next()?.trim().to_string();
            let v = parts.next()?.trim().to_string();
            if k.is_empty() {
                None
            } else {
                Some((k, v))
            }
        })
        .collect()
}
