use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("HTTP/Network error: {0}")]
    Network(#[from] reqwest::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serde(#[from] serde_json::Error),

    #[error("Regex error: {0}")]
    Regex(#[from] regex::Error),

    #[error("Ollama API error ({status}): {message}")]
    OllamaApi { status: u16, message: String },

    #[error("Ollama unreachable at {url}: {details}")]
    OllamaOffline { url: String, details: String },

    #[error("Configuration validation failed: {0}")]
    Validation(String),

    #[error("Security policy violation: {0}")]
    Security(String),

    #[error("Permission denied: {0}")]
    PermissionDenied(String),

    #[error("Task cancelled")]
    Cancelled,

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("{0}")]
    Other(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
