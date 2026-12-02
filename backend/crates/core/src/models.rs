use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub id: Uuid,
    pub owner_id: String,
    pub name: String,
    pub source_type: String,
    pub status: String,
    pub limitations_note: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexJob {
    pub id: Uuid,
    pub project_id: Uuid,
    pub status: String,
    pub stage: String,
    pub started_at: Option<DateTime<Utc>>,
    pub finished_at: Option<DateTime<Utc>>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub stats_json: Value,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct IndexStats {
    pub total_entries: usize,
    pub files_indexed: usize,
    pub files_skipped: usize,
    pub symbols_extracted: usize,
    pub relations_extracted: usize,
    pub chunks_created: usize,
    pub skipped_by_reason: std::collections::BTreeMap<String, usize>,
    pub languages_detected: std::collections::BTreeMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeFile {
    pub id: Uuid,
    pub project_id: Uuid,
    pub path: String,
    pub language: String,
    pub size_bytes: i64,
    pub content_hash: String,
    pub indexed_at: Option<DateTime<Utc>>,
    pub excluded_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Symbol {
    pub id: Uuid,
    pub project_id: Uuid,
    pub file_id: Uuid,
    pub name: String,
    pub kind: String,
    pub start_line: i32,
    pub end_line: i32,
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Relation {
    pub id: Uuid,
    pub project_id: Uuid,
    pub from_symbol_id: Option<Uuid>,
    pub to_symbol_id: Option<Uuid>,
    pub from_file_id: Uuid,
    pub to_file_id: Option<Uuid>,
    pub target_label: String,
    pub kind: String,
    pub confidence: f32,
    pub evidence_file_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodeChunk {
    pub id: Uuid,
    pub project_id: Uuid,
    pub file_id: Uuid,
    pub start_line: i32,
    pub end_line: i32,
    pub index_ref: String,
    pub content_hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub chunk_id: Uuid,
    pub file_id: Uuid,
    pub path: String,
    pub language: String,
    pub start_line: i32,
    pub end_line: i32,
    pub snippet: String,
    pub score: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ChatMode {
    Answer,
    Understand,
}

impl ChatMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Answer => "answer",
            Self::Understand => "understand",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Citation {
    pub id: Uuid,
    pub message_id: Uuid,
    pub chunk_id: Uuid,
    pub file_id: Uuid,
    pub path: String,
    pub start_line: i32,
    pub end_line: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnderstandLesson {
    pub overview: String,
    pub steps: Vec<String>,
    pub analogy: Option<String>,
    pub check_question: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatResponse {
    pub conversation_id: Uuid,
    pub message_id: Uuid,
    pub mode: ChatMode,
    pub answer: String,
    pub structured_lesson: Option<UnderstandLesson>,
    pub citations: Vec<Citation>,
    pub limitations: String,
    pub insufficient_evidence: bool,
    pub provider: String,
}
