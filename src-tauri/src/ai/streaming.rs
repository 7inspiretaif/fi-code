use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StreamTokenEvent {
    pub conversation_id: String,
    pub message_id: String,
    pub delta: String,
    pub kind: String, // "content" | "thinking"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentStatusEvent {
    pub conversation_id: String,
    pub state: String, // "idle" | "thinking" | "streaming" | "executing_tool" | "awaiting_approval" | "error" | "cancelled"
    pub iteration: usize,
    pub max_iterations: usize,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolExecutionEvent {
    pub conversation_id: String,
    pub tool_call_id: String,
    pub tool_name: String,
    pub arguments: Value,
    pub status: String, // "pending_approval" | "running" | "succeeded" | "failed" | "denied"
    pub result: Option<Value>,
    pub duration_ms: Option<u64>,
    pub diff_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRequestEvent {
    pub approval_id: String,
    pub conversation_id: String,
    pub tool_name: String,
    pub reason: String,
    pub risk_level: String, // "medium" | "high"
    pub arguments: Value,
    pub diff_preview: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentFinishedEvent {
    pub conversation_id: String,
    pub status: String, // "completed" | "cancelled" | "failed" | "max_iterations"
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModeResolvedEvent {
    pub conversation_id: String,
    pub selected_mode: String,
    pub resolved_mode: String,
    pub reason: String,
}
