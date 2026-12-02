use std::env;
use std::path::PathBuf;

/// Runtime configuration loaded from environment variables with safe MVP defaults.
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub database_url: String,
    pub api_bind: String,
    pub cors_origin: String,
    pub storage_dir: PathBuf,
    pub tantivy_dir: PathBuf,
    pub retention_hours: i64,
    pub max_zip_bytes: usize,
    pub max_zip_entries: usize,
    pub max_extracted_bytes: u64,
    pub max_text_file_bytes: usize,
    pub max_compression_ratio: u64,
    pub llm_provider: String,
    pub gemini_api_key: Option<String>,
    pub gemini_model: String,
    pub llm_timeout_secs: u64,
    pub max_context_chunks: usize,
    pub max_context_chars: usize,
    pub session_secret: String,
}

impl AppConfig {
    pub fn from_env() -> Self {
        Self {
            database_url: env_str(
                "DATABASE_URL",
                "postgres://repomind:repomind_dev@localhost:5432/repomind",
            ),
            api_bind: env_str("API_BIND", "0.0.0.0:8080"),
            cors_origin: env_str("CORS_ORIGIN", "http://localhost:3000"),
            storage_dir: PathBuf::from(env_str("STORAGE_DIR", "./data/storage")),
            tantivy_dir: PathBuf::from(env_str("TANTIVY_DIR", "./data/tantivy")),
            retention_hours: env_parse("RETENTION_HOURS", 24),
            max_zip_bytes: env_parse("MAX_ZIP_BYTES", 26_214_400), // 25 MB
            max_zip_entries: env_parse("MAX_ZIP_ENTRIES", 2_000),
            max_extracted_bytes: env_parse("MAX_EXTRACTED_BYTES", 104_857_600), // 100 MB
            max_text_file_bytes: env_parse("MAX_TEXT_FILE_BYTES", 1_048_576),   // 1 MB
            max_compression_ratio: env_parse("MAX_COMPRESSION_RATIO", 100),
            llm_provider: env_str("LLM_PROVIDER", "mock"),
            gemini_api_key: env::var("GEMINI_API_KEY")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            gemini_model: env_str("GEMINI_MODEL", "gemini-3-flash-preview"),
            llm_timeout_secs: env_parse("LLM_TIMEOUT_SECS", 45),
            max_context_chunks: env_parse("MAX_CONTEXT_CHUNKS", 8),
            max_context_chars: env_parse("MAX_CONTEXT_CHARS", 24_000),
            session_secret: env::var("SESSION_SECRET")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| s.len() >= 16)
                .unwrap_or_else(|| {
                    format!(
                        "{}{}",
                        uuid::Uuid::new_v4().simple(),
                        uuid::Uuid::new_v4().simple()
                    )
                }),
        }
    }
}

fn env_str(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

fn env_parse<T: std::str::FromStr>(key: &str, default: T) -> T {
    env::var(key)
        .ok()
        .and_then(|v| v.trim().parse::<T>().ok())
        .unwrap_or(default)
}
