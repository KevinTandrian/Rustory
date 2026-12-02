use thiserror::Error;

pub type Result<T> = std::result::Result<T, AppError>;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Permintaan tidak valid: {0}")]
    BadRequest(String),

    #[error("Akses ditolak atau sesi tidak valid: {0}")]
    Unauthorized(String),

    #[error("Data tidak ditemukan: {0}")]
    NotFound(String),

    #[error("Arsip tidak aman atau melebihi batas: {0}")]
    UnsafeArchive(String),

    #[error("Ukuran payload melebihi batas: {0}")]
    PayloadTooLarge(String),

    #[error("Kesalahan layanan LLM: {0}")]
    LlmProvider(String),

    #[error("Kesalahan internal: {0}")]
    Internal(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::BadRequest(_) => "BAD_REQUEST",
            Self::Unauthorized(_) => "UNAUTHORIZED",
            Self::NotFound(_) => "NOT_FOUND",
            Self::UnsafeArchive(_) => "UNSAFE_ARCHIVE",
            Self::PayloadTooLarge(_) => "PAYLOAD_TOO_LARGE",
            Self::LlmProvider(_) => "LLM_PROVIDER_ERROR",
            Self::Internal(_) => "INTERNAL_ERROR",
        }
    }
}
