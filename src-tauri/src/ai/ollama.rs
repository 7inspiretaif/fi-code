use crate::ai::models::{
    detect_capabilities, parse_modelfile_options, InstalledModel, LibraryModelEntry,
    ModelDetails, ModelShowDetails, OllamaChatMessage, OllamaConnectionStatus, OllamaToolCall,
    PullProgressEvent, RunningModelInfo, OLLAMA_SUPPORTED_OPTIONS,
};
use crate::config::EffectiveConfig;
use crate::error::{AppError, AppResult};
use futures::StreamExt;
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

#[derive(Clone)]
pub struct OllamaClient {
    http: Client,
    base_url: Arc<tokio::sync::RwLock<String>>,
}

#[derive(Debug, Deserialize)]
struct TagsResponse {
    models: Vec<TagModelRaw>,
}

#[derive(Debug, Deserialize)]
struct TagModelRaw {
    name: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    modified_at: Option<String>,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    digest: Option<String>,
    #[serde(default)]
    details: Option<ModelDetailsRaw>,
    #[serde(default)]
    capabilities: Option<Vec<String>>,
}

#[derive(Debug, Deserialize, Default)]
struct ModelDetailsRaw {
    parent_model: Option<String>,
    format: Option<String>,
    family: Option<String>,
    families: Option<Vec<String>>,
    parameter_size: Option<String>,
    quantization_level: Option<String>,
    context_length: Option<i32>,
    embedding_length: Option<i32>,
    runner: Option<String>,
}

impl From<ModelDetailsRaw> for ModelDetails {
    fn from(r: ModelDetailsRaw) -> Self {
        Self {
            parent_model: r.parent_model,
            format: r.format,
            family: r.family,
            families: r.families,
            parameter_size: r.parameter_size,
            quantization_level: r.quantization_level,
            context_length: r.context_length,
            embedding_length: r.embedding_length,
            runner: r.runner,
        }
    }
}

#[derive(Debug, Deserialize)]
struct PsResponse {
    models: Vec<PsModelRaw>,
}

#[derive(Debug, Deserialize)]
struct PsModelRaw {
    name: String,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    size_vram: u64,
    #[serde(default)]
    expires_at: Option<String>,
    #[serde(default)]
    context_length: Option<i32>,
}

#[derive(Debug, Deserialize)]
struct ShowResponse {
    #[serde(default)]
    modelfile: Option<String>,
    #[serde(default)]
    parameters: Option<String>,
    #[serde(default)]
    template: Option<String>,
    #[serde(default)]
    details: Option<ModelDetailsRaw>,
    #[serde(default)]
    capabilities: Option<Vec<String>>,
    #[serde(default)]
    model_info: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct VersionResponse {
    version: String,
}

#[derive(Debug, Deserialize)]
struct PullLine {
    #[serde(default)]
    status: String,
    #[serde(default)]
    digest: Option<String>,
    #[serde(default)]
    total: Option<u64>,
    #[serde(default)]
    completed: Option<u64>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ChatStreamLine {
    #[serde(default)]
    message: Option<ChatStreamMessage>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    done_reason: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    prompt_eval_count: Option<u64>,
    #[serde(default)]
    eval_count: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct ChatStreamMessage {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    thinking: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<OllamaToolCall>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatCompletionResult {
    pub content: String,
    pub thinking: String,
    pub tool_calls: Vec<OllamaToolCall>,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub done_reason: Option<String>,
}

impl OllamaClient {
    pub fn new(base_url: String) -> Self {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            http,
            base_url: Arc::new(tokio::sync::RwLock::new(Self::normalize_url(&base_url))),
        }
    }

    fn normalize_url(url: &str) -> String {
        url.trim().trim_end_matches('/').to_string()
    }

    pub async fn set_base_url(&self, url: String) {
        let mut guard = self.base_url.write().await;
        *guard = Self::normalize_url(&url);
    }

    pub async fn get_base_url(&self) -> String {
        self.base_url.read().await.clone()
    }

    pub async fn is_ollama_binary_installed() -> bool {
        let mut cmd = tokio::process::Command::new("ollama");
        cmd.arg("--version");
        #[cfg(target_os = "windows")]
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
        match tokio::time::timeout(Duration::from_secs(3), cmd.output()).await {
            Ok(Ok(out)) => out.status.success(),
            _ => false,
        }
    }

    pub async fn check_connection(&self) -> OllamaConnectionStatus {
        let url = self.get_base_url().await;
        let version_res = self
            .http
            .get(format!("{url}/api/version"))
            .timeout(Duration::from_secs(3))
            .send()
            .await;

        match version_res {
            Ok(resp) if resp.status().is_success() => {
                let ver = resp
                    .json::<VersionResponse>()
                    .await
                    .ok()
                    .map(|v| v.version);

                let model_count = match self
                    .http
                    .get(format!("{url}/api/tags"))
                    .timeout(Duration::from_secs(4))
                    .send()
                    .await
                {
                    Ok(r) if r.status().is_success() => r
                        .json::<TagsResponse>()
                        .await
                        .map(|t| t.models.len())
                        .unwrap_or(0),
                    _ => 0,
                };

                let loaded_models = self.list_running_models().await.unwrap_or_default();

                OllamaConnectionStatus {
                    connected: true,
                    installed: true,
                    url,
                    version: ver,
                    model_count,
                    loaded_models,
                    error: None,
                }
            }
            Ok(resp) => {
                let status = resp.status().as_u16();
                let body = resp.text().await.unwrap_or_default();
                let installed = Self::is_ollama_binary_installed().await;
                OllamaConnectionStatus {
                    connected: false,
                    installed,
                    url,
                    version: None,
                    model_count: 0,
                    loaded_models: vec![],
                    error: Some(format!("HTTP {status}: {body}")),
                }
            }
            Err(err) => {
                let installed = Self::is_ollama_binary_installed().await;
                OllamaConnectionStatus {
                    connected: false,
                    installed,
                    url,
                    version: None,
                    model_count: 0,
                    loaded_models: vec![],
                    error: Some(err.to_string()),
                }
            }
        }
    }

    pub async fn list_running_models(&self) -> AppResult<Vec<RunningModelInfo>> {
        let url = self.get_base_url().await;
        let resp = self
            .http
            .get(format!("{url}/api/ps"))
            .timeout(Duration::from_secs(4))
            .send()
            .await
            .map_err(|e| AppError::OllamaOffline {
                url: url.clone(),
                details: e.to_string(),
            })?;

        if !resp.status().is_success() {
            return Err(AppError::OllamaApi {
                status: resp.status().as_u16(),
                message: resp.text().await.unwrap_or_default(),
            });
        }

        let ps: PsResponse = resp.json().await?;
        Ok(ps
            .models
            .into_iter()
            .map(|m| RunningModelInfo {
                model: m.model.unwrap_or_else(|| m.name.clone()),
                name: m.name,
                size: m.size,
                size_vram: m.size_vram,
                expires_at: m.expires_at,
                context_length: m.context_length,
            })
            .collect())
    }

    pub async fn list_models(&self) -> AppResult<Vec<InstalledModel>> {
        let url = self.get_base_url().await;
        let resp = self
            .http
            .get(format!("{url}/api/tags"))
            .timeout(Duration::from_secs(6))
            .send()
            .await
            .map_err(|e| AppError::OllamaOffline {
                url: url.clone(),
                details: e.to_string(),
            })?;

        if !resp.status().is_success() {
            return Err(AppError::OllamaApi {
                status: resp.status().as_u16(),
                message: resp.text().await.unwrap_or_default(),
            });
        }

        let tags: TagsResponse = resp.json().await?;
        let running = self.list_running_models().await.unwrap_or_default();

        let futures = tags.models.into_iter().map(|raw| {
            let client = self.clone();
            let running_clone = running.clone();
            async move {
                let mut details: ModelDetails = raw.details.map(Into::into).unwrap_or_default();
                let mut raw_caps = raw.capabilities.unwrap_or_default();
                let mut template = None;

                if let Ok(show) = client.show_model(&raw.name).await {
                    if raw_caps.is_empty() {
                        raw_caps = show.capabilities.raw_capabilities.clone();
                    }
                    if details.context_length.is_none() {
                        details.context_length = show.context_length;
                    }
                    if details.parameter_size.is_none() {
                        details.parameter_size = show.details.parameter_size;
                    }
                    if details.quantization_level.is_none() {
                        details.quantization_level = show.details.quantization_level;
                    }
                    template = show.template;
                }

                let capabilities =
                    detect_capabilities(&raw.name, &raw_caps, &details, template.as_deref());
                let loaded = running_clone
                    .iter()
                    .find(|r| r.name == raw.name || r.model == raw.name);

                InstalledModel {
                    model: raw.model.unwrap_or_else(|| raw.name.clone()),
                    name: raw.name,
                    modified_at: raw.modified_at,
                    size: raw.size,
                    digest: raw.digest,
                    details,
                    capabilities,
                    supported_parameters: OLLAMA_SUPPORTED_OPTIONS
                        .iter()
                        .map(|s| s.to_string())
                        .collect(),
                    is_loaded: loaded.is_some(),
                    size_vram: loaded.map(|l| l.size_vram),
                }
            }
        });

        Ok(futures::future::join_all(futures).await)
    }

    pub async fn show_model(&self, model_name: &str) -> AppResult<ModelShowDetails> {
        let url = self.get_base_url().await;
        let resp = self
            .http
            .post(format!("{url}/api/show"))
            .json(&json!({ "model": model_name }))
            .timeout(Duration::from_secs(8))
            .send()
            .await
            .map_err(|e| AppError::OllamaOffline {
                url: url.clone(),
                details: e.to_string(),
            })?;

        if !resp.status().is_success() {
            return Err(AppError::OllamaApi {
                status: resp.status().as_u16(),
                message: resp.text().await.unwrap_or_default(),
            });
        }

        let raw: ShowResponse = resp.json().await?;
        let mut details: ModelDetails = raw.details.map(Into::into).unwrap_or_default();
        let raw_caps = raw.capabilities.unwrap_or_default();

        // Extract context_length from model_info if present (e.g. "*.context_length")
        let mut ctx_len = details.context_length;
        if ctx_len.is_none() {
            if let Some(Value::Object(map)) = &raw.model_info {
                for (k, v) in map {
                    if k.ends_with(".context_length") {
                        if let Some(num) = v.as_i64() {
                            ctx_len = Some(num as i32);
                            break;
                        }
                    }
                }
            }
        }
        details.context_length = ctx_len;

        let capabilities =
            detect_capabilities(model_name, &raw_caps, &details, raw.template.as_deref());
        let default_options = parse_modelfile_options(raw.parameters.as_deref());

        Ok(ModelShowDetails {
            name: model_name.to_string(),
            modelfile: raw.modelfile,
            parameters: raw.parameters,
            template: raw.template,
            details,
            capabilities,
            default_options,
            supported_parameters: OLLAMA_SUPPORTED_OPTIONS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            context_length: ctx_len,
        })
    }

    pub async fn unload_model(&self, model_name: &str) -> AppResult<()> {
        let url = self.get_base_url().await;
        let resp = self
            .http
            .post(format!("{url}/api/generate"))
            .json(&json!({
                "model": model_name,
                "keep_alive": 0
            }))
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| AppError::OllamaOffline {
                url: url.clone(),
                details: e.to_string(),
            })?;

        if !resp.status().is_success() {
            return Err(AppError::OllamaApi {
                status: resp.status().as_u16(),
                message: resp.text().await.unwrap_or_default(),
            });
        }
        Ok(())
    }

    pub async fn delete_model(&self, model_name: &str) -> AppResult<()> {
        let url = self.get_base_url().await;
        let resp = self
            .http
            .delete(format!("{url}/api/delete"))
            .json(&json!({ "model": model_name }))
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| AppError::OllamaOffline {
                url: url.clone(),
                details: e.to_string(),
            })?;

        if !resp.status().is_success() {
            return Err(AppError::OllamaApi {
                status: resp.status().as_u16(),
                message: resp.text().await.unwrap_or_default(),
            });
        }
        Ok(())
    }

    pub async fn pull_model<F>(
        &self,
        model_name: &str,
        cancel_notify: Arc<Notify>,
        mut on_progress: F,
    ) -> AppResult<()>
    where
        F: FnMut(PullProgressEvent) + Send,
    {
        let url = self.get_base_url().await;
        let resp = self
            .http
            .post(format!("{url}/api/pull"))
            .json(&json!({
                "model": model_name,
                "stream": true
            }))
            .send()
            .await
            .map_err(|e| AppError::OllamaOffline {
                url: url.clone(),
                details: e.to_string(),
            })?;

        if !resp.status().is_success() {
            return Err(AppError::OllamaApi {
                status: resp.status().as_u16(),
                message: resp.text().await.unwrap_or_default(),
            });
        }

        let mut stream = resp.bytes_stream();
        let mut buf = String::new();
        let start = Instant::now();
        let mut last_completed: u64 = 0;
        let mut last_tick = start;
        let mut current_speed: Option<f64> = None;

        loop {
            let chunk_opt = tokio::select! {
                _ = cancel_notify.notified() => {
                    on_progress(PullProgressEvent {
                        model: model_name.to_string(),
                        status: "cancelled".to_string(),
                        digest: None,
                        total: None,
                        completed: None,
                        speed_bytes_per_sec: None,
                        percent: None,
                        done: true,
                        error: Some("Download cancelled by user".to_string()),
                    });
                    return Err(AppError::Cancelled);
                }
                next = stream.next() => next,
            };

            let Some(chunk_res) = chunk_opt else {
                break;
            };
            let chunk = chunk_res?;
            buf.push_str(&String::from_utf8_lossy(&chunk));

            while let Some(pos) = buf.find('\n') {
                let line = buf[..pos].trim().to_string();
                buf.drain(..=pos);
                if line.is_empty() {
                    continue;
                }
                let parsed: PullLine = serde_json::from_str(&line)?;
                if let Some(err) = parsed.error {
                    on_progress(PullProgressEvent {
                        model: model_name.to_string(),
                        status: "error".to_string(),
                        digest: parsed.digest,
                        total: parsed.total,
                        completed: parsed.completed,
                        speed_bytes_per_sec: None,
                        percent: None,
                        done: true,
                        error: Some(err.clone()),
                    });
                    return Err(AppError::OllamaApi {
                        status: 400,
                        message: err,
                    });
                }

                let now = Instant::now();
                let dt = now.duration_since(last_tick).as_secs_f64();
                if let Some(comp) = parsed.completed {
                    if dt >= 0.4 && comp >= last_completed {
                        current_speed = Some((comp - last_completed) as f64 / dt);
                        last_completed = comp;
                        last_tick = now;
                    }
                }
                let percent = match (parsed.completed, parsed.total) {
                    (Some(c), Some(t)) if t > 0 => Some(((c as f64 / t as f64) * 100.0).min(100.0)),
                    _ => None,
                };
                let is_done = parsed.status.eq_ignore_ascii_case("success");
                on_progress(PullProgressEvent {
                    model: model_name.to_string(),
                    status: parsed.status,
                    digest: parsed.digest,
                    total: parsed.total,
                    completed: parsed.completed,
                    speed_bytes_per_sec: current_speed,
                    percent,
                    done: is_done,
                    error: None,
                });
            }
        }

        Ok(())
    }

    pub async fn browse_library_models(&self, query: &str) -> AppResult<Vec<LibraryModelEntry>> {
        let q = query.trim();
        let target_url = if q.is_empty() {
            "https://ollama.com/search".to_string()
        } else {
            format!(
                "https://ollama.com/search?q={}",
                q.replace(' ', "+")
            )
        };

        let resp = self
            .http
            .get(&target_url)
            .header("User-Agent", "FI-Code/0.1 (Local Ollama Client)")
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| {
                AppError::Other(format!(
                    "Unable to reach ollama.com model library (check internet connection): {e}"
                ))
            })?;

        if !resp.status().is_success() {
            return Err(AppError::Other(format!(
                "ollama.com returned HTTP {}",
                resp.status().as_u16()
            )));
        }

        let html = resp.text().await?;
        Ok(parse_ollama_search_html(&html))
    }

    pub fn build_ollama_options(cfg: &EffectiveConfig) -> AppResult<(Map<String, Value>, Option<String>)> {
        if !cfg.validation_errors.is_empty() {
            return Err(AppError::Validation(cfg.validation_errors.join("; ")));
        }

        let mut opts = Map::new();
        let g = &cfg.generation;
        if let Some(v) = g.temperature {
            opts.insert("temperature".into(), json!(v));
        }
        if let Some(v) = g.top_p {
            opts.insert("top_p".into(), json!(v));
        }
        if let Some(v) = g.top_k {
            opts.insert("top_k".into(), json!(v));
        }
        if let Some(v) = g.min_p {
            opts.insert("min_p".into(), json!(v));
        }
        if let Some(v) = g.repeat_penalty {
            opts.insert("repeat_penalty".into(), json!(v));
        }
        if let Some(v) = g.repeat_last_n {
            opts.insert("repeat_last_n".into(), json!(v));
        }
        if let Some(v) = g.seed {
            opts.insert("seed".into(), json!(v));
        }
        if let Some(v) = g.num_predict {
            opts.insert("num_predict".into(), json!(v));
        }
        if let Some(v) = &g.stop {
            if !v.is_empty() {
                opts.insert("stop".into(), json!(v));
            }
        }
        if let Some(v) = g.mirostat {
            opts.insert("mirostat".into(), json!(v));
        }
        if let Some(v) = g.mirostat_tau {
            opts.insert("mirostat_tau".into(), json!(v));
        }
        if let Some(v) = g.mirostat_eta {
            opts.insert("mirostat_eta".into(), json!(v));
        }
        if let Some(v) = g.typical_p {
            opts.insert("typical_p".into(), json!(v));
        }
        if let Some(v) = g.presence_penalty {
            opts.insert("presence_penalty".into(), json!(v));
        }
        if let Some(v) = g.frequency_penalty {
            opts.insert("frequency_penalty".into(), json!(v));
        }

        let r = &cfg.resources;
        if let Some(v) = r.num_ctx {
            opts.insert("num_ctx".into(), json!(v));
        }
        if let Some(v) = r.num_gpu {
            opts.insert("num_gpu".into(), json!(v));
        }
        if let Some(v) = r.num_thread {
            opts.insert("num_thread".into(), json!(v));
        }
        if let Some(v) = r.num_batch {
            opts.insert("num_batch".into(), json!(v));
        }

        Ok((opts, r.keep_alive.clone()))
    }

    pub async fn chat_stream<F>(
        &self,
        model: &str,
        messages: Vec<OllamaChatMessage>,
        tools: Option<Vec<Value>>,
        effective_cfg: &EffectiveConfig,
        cancel_notify: Arc<Notify>,
        mut on_delta: F,
    ) -> AppResult<ChatCompletionResult>
    where
        F: FnMut(&str, &str) + Send, // (kind: "content"|"thinking", delta)
    {
        let (options, keep_alive) = Self::build_ollama_options(effective_cfg)?;
        let url = self.get_base_url().await;

        let mut payload = Map::new();
        payload.insert("model".into(), json!(model));
        payload.insert("messages".into(), json!(messages));
        payload.insert("stream".into(), json!(true));
        payload.insert("options".into(), Value::Object(options));
        if let Some(ka) = keep_alive {
            payload.insert("keep_alive".into(), json!(ka));
        }
        if let Some(t) = tools {
            if !t.is_empty() {
                payload.insert("tools".into(), json!(t));
            }
        }

        let resp = tokio::select! {
            _ = cancel_notify.notified() => return Err(AppError::Cancelled),
            res = self.http.post(format!("{url}/api/chat")).json(&Value::Object(payload)).send() => {
                res.map_err(|e| AppError::OllamaOffline { url: url.clone(), details: e.to_string() })?
            }
        };

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::OllamaApi {
                status,
                message: text,
            });
        }

        let mut stream = resp.bytes_stream();
        let mut buf = String::new();
        let mut content = String::new();
        let mut thinking = String::new();
        let mut tool_calls: Vec<OllamaToolCall> = Vec::new();
        let mut prompt_tokens = 0;
        let mut completion_tokens = 0;
        let mut done_reason = None;

        loop {
            let chunk_opt = tokio::select! {
                _ = cancel_notify.notified() => return Err(AppError::Cancelled),
                next = stream.next() => next,
            };
            let Some(chunk_res) = chunk_opt else {
                break;
            };
            let chunk = chunk_res?;
            buf.push_str(&String::from_utf8_lossy(&chunk));

            while let Some(pos) = buf.find('\n') {
                let line = buf[..pos].trim().to_string();
                buf.drain(..=pos);
                if line.is_empty() {
                    continue;
                }
                let parsed: ChatStreamLine = serde_json::from_str(&line)?;
                if let Some(err) = parsed.error {
                    return Err(AppError::OllamaApi {
                        status: 400,
                        message: err,
                    });
                }

                if let Some(msg) = parsed.message {
                    if let Some(t) = msg.thinking {
                        if !t.is_empty() {
                            thinking.push_str(&t);
                            on_delta("thinking", &t);
                        }
                    }
                    if let Some(c) = msg.content {
                        if !c.is_empty() {
                            content.push_str(&c);
                            on_delta("content", &c);
                        }
                    }
                    if let Some(tcs) = msg.tool_calls {
                        for tc in tcs {
                            tool_calls.push(tc);
                        }
                    }
                }

                if parsed.done {
                    prompt_tokens = parsed.prompt_eval_count.unwrap_or(0);
                    completion_tokens = parsed.eval_count.unwrap_or(0);
                    done_reason = parsed.done_reason;
                }
            }
        }

        Ok(ChatCompletionResult {
            content,
            thinking,
            tool_calls,
            prompt_tokens,
            completion_tokens,
            done_reason,
        })
    }

    /// Calls Ollama's official `/api/embed` endpoint for batch vector embeddings.
    pub async fn embed(&self, model: &str, inputs: Vec<String>) -> AppResult<Vec<Vec<f32>>> {
        if inputs.is_empty() {
            return Ok(Vec::new());
        }
        let url = self.get_base_url().await;
        let resp = self
            .http
            .post(format!("{url}/api/embed"))
            .json(&json!({
                "model": model,
                "input": inputs
            }))
            .timeout(Duration::from_secs(60))
            .send()
            .await
            .map_err(|e| AppError::OllamaOffline {
                url: url.clone(),
                details: e.to_string(),
            })?;

        if !resp.status().is_success() {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            return Err(AppError::OllamaApi {
                status,
                message: text,
            });
        }

        #[derive(Deserialize)]
        struct EmbedResponse {
            embeddings: Vec<Vec<f32>>,
        }

        let parsed: EmbedResponse = resp.json().await?;
        Ok(parsed.embeddings)
    }
}

fn parse_ollama_search_html(html: &str) -> Vec<LibraryModelEntry> {
    let item_re = Regex::new(r#"(?s)<li[^>]*x-test-model[^>]*>(.*?)</li>"#).unwrap();
    let href_re = Regex::new(r#"href="/library/([^"/?#]+)""#).unwrap();
    let desc_re = Regex::new(r#"(?s)<p[^>]*class="[^"]*max-w-lg[^"]*"[^>]*>(.*?)</p>"#).unwrap();
    let pull_re = Regex::new(r#"x-test-pull-count[^>]*>([^<]+)<"#).unwrap();
    let size_re = Regex::new(r#"x-test-size[^>]*>([^<]+)<"#).unwrap();
    let cap_re = Regex::new(r#"x-test-capability[^>]*>([^<]+)<"#).unwrap();
    let tag_strip = Regex::new(r#"<[^>]+>"#).unwrap();

    let mut results = Vec::new();
    for cap in item_re.captures_iter(html) {
        let block = &cap[1];
        let Some(name_cap) = href_re.captures(block) else {
            continue;
        };
        let name = name_cap[1].trim().to_string();
        if results.iter().any(|r: &LibraryModelEntry| r.name == name) {
            continue;
        }
        let description = desc_re
            .captures(block)
            .map(|c| {
                tag_strip
                    .replace_all(&c[1], "")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let pulls = pull_re.captures(block).map(|c| c[1].trim().to_string());
        let tags: Vec<String> = size_re
            .captures_iter(block)
            .map(|c| c[1].trim().to_string())
            .collect();
        let capabilities: Vec<String> = cap_re
            .captures_iter(block)
            .map(|c| c[1].trim().to_string())
            .collect();

        results.push(LibraryModelEntry {
            name,
            description,
            pulls,
            tags,
            capabilities,
            updated: None,
        });
        if results.len() >= 30 {
            break;
        }
    }
    results
}
