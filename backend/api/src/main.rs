use axum::{
    extract::{DefaultBodyLimit, Multipart, Path, Query, State},
    http::{HeaderMap, HeaderValue, Method, Request, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{Duration, Utc};
use repomind_core::{AppConfig, AppError, ChatMode, ChatResponse};
use repomind_db::Database;
use repomind_indexer::search_project_index;
use repomind_ingestion::{normalize_safe_path, redact_secrets};
use repomind_llm::{build_provider, validate_citations, ContextChunk, LlmProvider, LlmRequest};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Mutex;
use tower_http::cors::CorsLayer;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

#[derive(Default)]
struct AppMetrics {
    uploads_total: AtomicU64,
    chats_total: AtomicU64,
    llm_errors_total: AtomicU64,
}

#[derive(Default)]
struct RateLimiter {
    buckets: Mutex<HashMap<String, Vec<Instant>>>,
}

impl RateLimiter {
    async fn check(&self, key: &str, max_requests: usize, window_secs: u64) -> ApiResult<()> {
        let now = Instant::now();
        let mut map = self.buckets.lock().await;
        let list = map.entry(key.to_string()).or_default();
        list.retain(|t| now.duration_since(*t).as_secs() < window_secs);
        if list.len() >= max_requests {
            return Err(AppError::BadRequest(format!(
                "Terlalu banyak permintaan (batas {max_requests} per {window_secs} detik). Coba sebentar lagi."
            ))
            .into());
        }
        list.push(now);
        Ok(())
    }
}

#[derive(Clone)]
struct AppState {
    db: Database,
    config: AppConfig,
    llm: Arc<Box<dyn LlmProvider>>,
    limiter: Arc<RateLimiter>,
    metrics: Arc<AppMetrics>,
}

struct ApiError(AppError);

impl From<AppError> for ApiError {
    fn from(e: AppError) -> Self {
        Self(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            AppError::BadRequest(_) | AppError::UnsafeArchive(_) => StatusCode::BAD_REQUEST,
            AppError::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            AppError::NotFound(_) => StatusCode::NOT_FOUND,
            AppError::PayloadTooLarge(_) => StatusCode::PAYLOAD_TOO_LARGE,
            AppError::LlmProvider(_) => StatusCode::BAD_GATEWAY,
            AppError::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let body = serde_json::json!({
            "error": {
                "code": self.0.code(),
                "message": self.0.to_string(),
            }
        });
        (status, Json(body)).into_response()
    }
}

type ApiResult<T> = std::result::Result<T, ApiError>;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse()?))
        .init();

    let config = AppConfig::from_env();
    fs::create_dir_all(&config.storage_dir)?;
    fs::create_dir_all(&config.tantivy_dir)?;

    let db = Database::connect(&config.database_url).await?;
    db.migrate().await?;

    let llm = Arc::new(build_provider(&config));
    tracing::info!(provider = %llm.provider_name(), "LLM Adapter siap");

    let max_body = config.max_zip_bytes + 1_048_576;
    let cors_origin = config
        .cors_origin
        .parse::<HeaderValue>()
        .unwrap_or_else(|_| HeaderValue::from_static("http://localhost:3000"));

    let cors = CorsLayer::new()
        .allow_origin(cors_origin)
        .allow_methods([Method::GET, Method::POST, Method::DELETE, Method::OPTIONS])
        .allow_headers([
            axum::http::header::CONTENT_TYPE,
            axum::http::header::HeaderName::from_static("x-session-id"),
        ]);

    let state = AppState {
        db,
        config: config.clone(),
        llm,
        limiter: Arc::new(RateLimiter::default()),
        metrics: Arc::new(AppMetrics::default()),
    };

    let app = Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/api/session", post(issue_session))
        .route("/api/projects", post(create_project).get(list_projects))
        .route("/api/projects/demo", post(create_demo_project))
        .route(
            "/api/projects/:id",
            get(get_project).delete(delete_project),
        )
        .route("/api/projects/:id/jobs/:job_id", get(get_job))
        .route("/api/projects/:id/files", get(list_files))
        .route("/api/projects/:id/files/:file_id", get(get_file_snippet))
        .route("/api/projects/:id/search", get(search_project))
        .route("/api/projects/:id/chat", post(chat_project))
        .route("/api/projects/:id/graph", get(get_project_graph))
        .layer(DefaultBodyLimit::max(max_body))
        .layer(middleware::from_fn(security_headers))
        .layer(cors)
        .with_state(state);

    let listener = tokio::net::TcpListener::bind(&config.api_bind).await?;
    tracing::info!(bind = %config.api_bind, "RepoMind API berjalan");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn security_headers(req: Request<axum::body::Body>, next: Next) -> Response {
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert("cache-control", HeaderValue::from_static("no-store"));
    resp
}

fn hmac_sha256_hex(secret: &str, data: &str) -> String {
    let mut key_block = [0u8; 64];
    let key_bytes = secret.as_bytes();
    if key_bytes.len() > 64 {
        let mut h = Sha256::new();
        h.update(key_bytes);
        key_block[..32].copy_from_slice(&h.finalize());
    } else {
        key_block[..key_bytes.len()].copy_from_slice(key_bytes);
    }

    let mut o_pad = [0x5cu8; 64];
    let mut i_pad = [0x36u8; 64];
    for i in 0..64 {
        o_pad[i] ^= key_block[i];
        i_pad[i] ^= key_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(i_pad);
    inner.update(data.as_bytes());
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(o_pad);
    outer.update(inner_hash);
    hex::encode(outer.finalize())
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.bytes().zip(b.bytes()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn issue_session(State(state): State<AppState>) -> impl IntoResponse {
    let id = Uuid::new_v4().to_string();
    let sig = hmac_sha256_hex(&state.config.session_secret, &id);
    Json(serde_json::json!({
        "session_token": format!("{id}.{sig}")
    }))
}

fn extract_owner_id(headers: &HeaderMap, secret: &str) -> ApiResult<String> {
    if let Some(val) = headers.get("x-session-id").and_then(|v| v.to_str().ok()) {
        let trimmed = val.trim();
        if let Some((id_part, sig_part)) = trimmed.split_once('.') {
            if Uuid::parse_str(id_part).is_ok() {
                let expected = hmac_sha256_hex(secret, id_part);
                if constant_time_eq(sig_part, &expected) {
                    return Ok(id_part.to_string());
                }
            }
        }
    }
    Err(AppError::Unauthorized(
        "Token sesi tidak valid atau kedaluwarsa. Muat ulang halaman untuk memperbarui sesi."
            .into(),
    )
    .into())
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok" }))
}

async fn ready(State(state): State<AppState>) -> ApiResult<impl IntoResponse> {
    state.db.health_check().await?;
    Ok(Json(serde_json::json!({
        "status": "ready",
        "llm_provider": state.llm.provider_name(),
        "metrics": {
            "uploads_total": state.metrics.uploads_total.load(Ordering::Relaxed),
            "chats_total": state.metrics.chats_total.load(Ordering::Relaxed),
            "llm_errors_total": state.metrics.llm_errors_total.load(Ordering::Relaxed),
        }
    })))
}

async fn create_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut multipart: Multipart,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    state
        .limiter
        .check(&format!("upload:{owner_id}"), 5, 300)
        .await?;
    if state.db.count_active_projects_by_owner(&owner_id).await? >= 5 {
        return Err(AppError::BadRequest(
            "Batas maksimal 5 proyek aktif per sesi tercapai. Hapus proyek lama terlebih dahulu."
                .into(),
        )
        .into());
    }

    let project_id = Uuid::new_v4();
    let project_dir = state.config.storage_dir.join(project_id.to_string());
    let zip_path = project_dir.join("archive.zip");
    let mut project_name: Option<String> = None;
    let mut total_written: usize = 0;
    let mut has_file = false;

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart upload gagal: {e}")))?
    {
        let name = field.name().unwrap_or("").to_string();
        if name == "name" {
            let text = field
                .text()
                .await
                .map_err(|e| AppError::BadRequest(e.to_string()))?;
            if !text.trim().is_empty() {
                project_name = Some(text.trim().chars().take(120).collect());
            }
        } else if name == "file" {
            has_file = true;
            if project_name.is_none() {
                if let Some(fname) = field.file_name() {
                    let clean = fname.trim_end_matches(".zip").trim();
                    if !clean.is_empty() {
                        project_name = Some(clean.chars().take(120).collect());
                    }
                }
            }
            fs::create_dir_all(&project_dir)
                .map_err(|e| AppError::Internal(format!("Gagal membuat direktori project: {e}")))?;
            let mut f = fs::File::create(&zip_path)
                .map_err(|e| AppError::Internal(format!("Gagal menyimpan arsip sementara: {e}")))?;

            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|e| {
                    let _ = fs::remove_dir_all(&project_dir);
                    AppError::PayloadTooLarge(format!("Gagal membaca stream ZIP: {e}"))
                })?
            {
                total_written += chunk.len();
                if total_written > state.config.max_zip_bytes {
                    let _ = fs::remove_dir_all(&project_dir);
                    return Err(AppError::PayloadTooLarge(format!(
                        "Ukuran ZIP melebihi batas {} MB",
                        state.config.max_zip_bytes / (1024 * 1024)
                    ))
                    .into());
                }
                if let Err(e) = f.write_all(&chunk) {
                    let _ = fs::remove_dir_all(&project_dir);
                    return Err(AppError::Internal(format!(
                        "Gagal menulis arsip sementara: {e}"
                    ))
                    .into());
                }
            }
        }
    }

    if !has_file || total_written == 0 {
        let _ = fs::remove_dir_all(&project_dir);
        return Err(AppError::BadRequest("Field 'file' (arsip ZIP) wajib diisi dan tidak boleh kosong".into()).into());
    }

    let expires_at = Utc::now() + Duration::hours(state.config.retention_hours);
    let final_name = project_name.unwrap_or_else(|| "Untitled Repository".to_string());

    let (project, job) = state
        .db
        .create_project_with_job(project_id, &owner_id, &final_name, expires_at)
        .await?;
    state.metrics.uploads_total.fetch_add(1, Ordering::Relaxed);

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "project_id": project.id,
            "job_id": job.id,
            "status": project.status,
            "expires_at": project.expires_at,
        })),
    ))
}

async fn create_demo_project(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> ApiResult<(StatusCode, Json<serde_json::Value>)> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    state
        .limiter
        .check(&format!("upload:{owner_id}"), 5, 300)
        .await?;
    if state.db.count_active_projects_by_owner(&owner_id).await? >= 5 {
        return Err(AppError::BadRequest(
            "Batas maksimal 5 proyek aktif per sesi tercapai. Hapus proyek lama terlebih dahulu."
                .into(),
        )
        .into());
    }

    let demo_dir = PathBuf::from("./fixtures/demo-rust-ts");
    if !demo_dir.exists() {
        return Err(AppError::NotFound("Folder proyek demo tidak ditemukan di server".into()).into());
    }

    let project_id = Uuid::new_v4();
    let project_dir = state.config.storage_dir.join(project_id.to_string());
    fs::create_dir_all(&project_dir)
        .map_err(|e| AppError::Internal(format!("Gagal membuat direktori demo: {e}")))?;
    let zip_path = project_dir.join("archive.zip");

    let file = fs::File::create(&zip_path)
        .map_err(|e| AppError::Internal(format!("Gagal membuat arsip demo: {e}")))?;
    let mut zw = ZipWriter::new(file);
    let opts = SimpleFileOptions::default();

    fn add_dir_to_zip(
        zw: &mut ZipWriter<fs::File>,
        base: &std::path::Path,
        dir: &std::path::Path,
        opts: SimpleFileOptions,
    ) -> std::io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                add_dir_to_zip(zw, base, &path, opts)?;
            } else {
                let rel = path.strip_prefix(base).unwrap_or(&path);
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                zw.start_file(format!("demo-rust-ts/{rel_str}"), opts)?;
                let bytes = fs::read(&path)?;
                zw.write_all(&bytes)?;
            }
        }
        Ok(())
    }

    add_dir_to_zip(&mut zw, &demo_dir, &demo_dir, opts)
        .and_then(|_| zw.finish().map(|_| ()).map_err(std::io::Error::other))
        .map_err(|e| {
            let _ = fs::remove_dir_all(&project_dir);
            AppError::Internal(format!("Gagal mengemas proyek demo: {e}"))
        })?;

    let expires_at = Utc::now() + Duration::hours(state.config.retention_hours);
    let (project, job) = state
        .db
        .create_project_with_job(project_id, &owner_id, "Demo: Rust + TypeScript", expires_at)
        .await?;
    state.metrics.uploads_total.fetch_add(1, Ordering::Relaxed);

    Ok((
        StatusCode::CREATED,
        Json(serde_json::json!({
            "project_id": project.id,
            "job_id": job.id,
            "status": project.status,
            "expires_at": project.expires_at,
        })),
    ))
}

#[derive(Deserialize)]
struct PaginationQuery {
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn list_projects(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<PaginationQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    let limit = q.limit.unwrap_or(20).clamp(1, 50);
    let offset = q.offset.unwrap_or(0).max(0);
    let projects = state
        .db
        .list_projects_by_owner(&owner_id, limit, offset)
        .await?;
    Ok(Json(serde_json::json!({ "projects": projects })))
}

async fn get_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    let project = state.db.get_project_by_owner(id, &owner_id).await?;
    let latest_job = state.db.get_latest_job_for_project(id).await?;
    Ok(Json(serde_json::json!({
        "project": project,
        "latest_job": latest_job,
        "llm_provider": state.llm.provider_name(),
        "limits": {
            "max_zip_mb": state.config.max_zip_bytes / (1024 * 1024),
            "max_entries": state.config.max_zip_entries,
            "max_extracted_mb": state.config.max_extracted_bytes / (1024 * 1024),
            "max_file_mb": state.config.max_text_file_bytes / (1024 * 1024),
            "retention_hours": state.config.retention_hours,
        }
    })))
}

async fn get_job(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((project_id, job_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<serde_json::Value>> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    let job = state
        .db
        .get_job_for_owner(project_id, job_id, &owner_id)
        .await?;
    Ok(Json(serde_json::json!({ "job": job })))
}

async fn list_files(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    let _ = state.db.get_project_by_owner(project_id, &owner_id).await?;
    let files = state.db.list_project_files(project_id).await?;
    Ok(Json(serde_json::json!({ "files": files })))
}

#[derive(Deserialize)]
struct SnippetQuery {
    start_line: Option<usize>,
    end_line: Option<usize>,
}

async fn get_file_snippet(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((project_id, file_id)): Path<(Uuid, Uuid)>,
    Query(q): Query<SnippetQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    let _ = state.db.get_project_by_owner(project_id, &owner_id).await?;
    let file = state.db.get_project_file(project_id, file_id).await?;

    if let Some(reason) = &file.excluded_reason {
        return Err(AppError::BadRequest(format!(
            "File ini dilewati saat indexing ({reason}) dan tidak dapat dibuka"
        ))
        .into());
    }

    let safe_rel = normalize_safe_path(&file.path)?;
    let full_path = state
        .config
        .storage_dir
        .join(project_id.to_string())
        .join("src")
        .join(safe_rel);

    let content = fs::read_to_string(&full_path)
        .map_err(|_| AppError::NotFound("Konten file sementara tidak lagi tersedia".into()))?;

    let all_lines: Vec<&str> = content.lines().collect();
    let total_lines = all_lines.len();
    let start = q.start_line.unwrap_or(1).max(1);
    let end = q
        .end_line
        .unwrap_or((start + 249).min(total_lines.max(1)))
        .min(total_lines.max(1))
        .min(start + 299);

    let slice = if total_lines == 0 || start > total_lines {
        String::new()
    } else {
        all_lines[(start - 1)..end].join("\n")
    };

    let symbols = state.db.list_file_symbols(project_id, file_id).await?;

    Ok(Json(serde_json::json!({
        "file": file,
        "start_line": start,
        "end_line": end,
        "total_lines": total_lines,
        "content": slice,
        "symbols": symbols,
    })))
}

#[derive(Deserialize)]
struct SearchQuery {
    q: Option<String>,
    limit: Option<usize>,
}

async fn search_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<Uuid>,
    Query(q): Query<SearchQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    let _ = state.db.get_project_by_owner(project_id, &owner_id).await?;
    let query_text = q.q.unwrap_or_default();
    let limit = q.limit.unwrap_or(15).clamp(1, 50);

    let index_dir = state.config.tantivy_dir.join(project_id.to_string());
    let hits = search_project_index(&index_dir, &query_text, limit)?;
    Ok(Json(serde_json::json!({ "hits": hits })))
}

#[derive(Deserialize)]
struct ChatRequestBody {
    question: String,
    mode: ChatMode,
    conversation_id: Option<Uuid>,
    depth: Option<String>,
    llm_consent: Option<bool>,
}

async fn chat_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<Uuid>,
    Json(body): Json<ChatRequestBody>,
) -> ApiResult<Json<ChatResponse>> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    state
        .limiter
        .check(&format!("chat:{owner_id}"), 20, 60)
        .await?;
    state.metrics.chats_total.fetch_add(1, Ordering::Relaxed);
    let project = state.db.get_project_by_owner(project_id, &owner_id).await?;

    if !body.llm_consent.unwrap_or(false) {
        return Err(AppError::BadRequest(
            "Persetujuan eksplisit pengiriman potongan kode ke LLM (llm_consent=true) diperlukan"
                .into(),
        )
        .into());
    }

    let question = body.question.trim();
    if question.is_empty() || question.len() > 2000 {
        return Err(AppError::BadRequest("Pertanyaan harus antara 1 hingga 2000 karakter".into()).into());
    }

    let index_dir = state.config.tantivy_dir.join(project_id.to_string());
    let mut hits =
        search_project_index(&index_dir, question, state.config.max_context_chunks * 3)?;

    let is_code_lang = |lang: &str| {
        matches!(
            lang,
            "rust" | "typescript" | "javascript" | "python" | "go"
        )
    };
    hits.sort_by_key(|h| if is_code_lang(&h.language) { 0 } else { 1 });

    let q_lower = question.to_lowercase();
    let is_broad_or_followup = body.conversation_id.is_some()
        || [
            "alur utama",
            "proyek ini",
            "project ini",
            "program ini",
            "folder ini",
            "sebenarnya dibuat",
            "tentang apa",
            "cara kerja",
            "fungsi apa",
            "bagian apa",
            "jelaskan",
            "rinci",
            "sederhana",
        ]
        .iter()
        .any(|kw| q_lower.contains(kw));

    let has_code_hit = hits.iter().any(|h| is_code_lang(&h.language));
    if is_broad_or_followup || !has_code_hit && is_broad_or_followup {
        let primary = state
            .db
            .list_primary_code_chunks(project_id, state.config.max_context_chunks as i64)
            .await?;
        let mut supplemented = Vec::new();
        for (chunk_id, file_id, path, language, start_line, end_line) in primary {
            supplemented.push(repomind_core::SearchHit {
                chunk_id,
                file_id,
                path,
                language,
                start_line,
                end_line,
                snippet: String::new(),
                score: 1.0,
            });
        }
        // Keep lexical code hits first, then remaining primary code chunks
        let mut merged: Vec<_> = hits.into_iter().filter(|h| is_code_lang(&h.language)).collect();
        merged.extend(supplemented);
        hits = merged;
    }

    hits.truncate(state.config.max_context_chunks);

    let mut context_chunks = Vec::new();
    let mut total_chars = 0usize;
    let mut seen_chunks = HashSet::new();

    for hit in hits {
        if !seen_chunks.insert(hit.chunk_id) {
            continue;
        }
        if let Ok(safe_rel) = normalize_safe_path(&hit.path) {
            let full_path = state
                .config
                .storage_dir
                .join(project_id.to_string())
                .join("src")
                .join(safe_rel);
            if let Ok(file_text) = fs::read_to_string(&full_path) {
                let lines: Vec<&str> = file_text.lines().collect();
                let start_idx = (hit.start_line.max(1) - 1) as usize;
                let end_idx = (hit.end_line as usize).min(lines.len());
                if start_idx < end_idx {
                    let raw_slice = lines[start_idx..end_idx].join("\n");
                    let safe_slice = redact_secrets(&raw_slice);
                    if total_chars + safe_slice.len() > state.config.max_context_chars {
                        break;
                    }
                    total_chars += safe_slice.len();
                    context_chunks.push(ContextChunk {
                        chunk_id: hit.chunk_id,
                        file_id: hit.file_id,
                        path: hit.path,
                        language: hit.language,
                        start_line: hit.start_line,
                        end_line: hit.end_line,
                        content: safe_slice,
                    });
                }
            }
        }
    }

    let conv_id = state
        .db
        .create_or_get_conversation(project_id, &owner_id, &body.mode, body.conversation_id)
        .await?;
    let history = state.db.list_recent_messages(conv_id, 4).await?;

    let llm_req = LlmRequest {
        question: question.to_string(),
        mode: body.mode.clone(),
        depth: body.depth.clone(),
        history,
        chunks: context_chunks.clone(),
    };

    let raw_out = match state.llm.generate(&llm_req).await {
        Ok(out) => out,
        Err(e) => {
            state.metrics.llm_errors_total.fetch_add(1, Ordering::Relaxed);
            return Err(e.into());
        }
    };

    let draft_msg_id = Uuid::new_v4();
    let citations = validate_citations(&raw_out.citations, &context_chunks, draft_msg_id);
    let insufficient = raw_out.insufficient_evidence || (citations.is_empty() && !context_chunks.is_empty());

    let answer = if insufficient && citations.is_empty() && !context_chunks.is_empty() {
        format!(
            "{}\n\n(Catatan: Model tidak menyertakan sitasi yang terverifikasi pada potongan kode terpilih, sehingga bukti dianggap belum cukup.)",
            raw_out.answer
        )
    } else {
        raw_out.answer
    };

    let provider_name = state.llm.provider_name();
    let saved_msg_id = state
        .db
        .save_chat_turn(
            conv_id,
            question,
            &answer,
            raw_out.structured_lesson.as_ref(),
            &provider_name,
            &citations,
        )
        .await?;

    let limitations = project.limitations_note.unwrap_or_else(|| {
        "Jawaban hanya didasarkan pada potongan kode yang ditemukan di indeks leksikal.".to_string()
    });

    Ok(Json(ChatResponse {
        conversation_id: conv_id,
        message_id: saved_msg_id,
        mode: body.mode,
        answer,
        structured_lesson: raw_out.structured_lesson,
        citations,
        limitations,
        insufficient_evidence: insufficient,
        provider: provider_name,
    }))
}

#[derive(Deserialize)]
struct GraphQuery {
    limit: Option<i64>,
}

#[derive(Serialize)]
struct GraphNode {
    id: String,
    label: String,
    language: String,
    file_id: Uuid,
}

#[derive(Serialize)]
struct GraphEdge {
    id: String,
    source: String,
    target: String,
    kind: String,
    confidence: f32,
    target_label: String,
}

async fn get_project_graph(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<Uuid>,
    Query(q): Query<GraphQuery>,
) -> ApiResult<Json<serde_json::Value>> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    let _ = state.db.get_project_by_owner(project_id, &owner_id).await?;

    let limit = q.limit.unwrap_or(60).clamp(1, 150);
    let files = state.db.list_project_files(project_id).await?;
    let relations = state.db.list_project_relations(project_id, limit).await?;

    let file_map: HashMap<Uuid, _> = files
        .iter()
        .filter(|f| f.excluded_reason.is_none())
        .map(|f| (f.id, f))
        .collect();

    let mut nodes = Vec::new();
    let mut node_ids = HashSet::new();
    let mut edges = Vec::new();

    for rel in relations {
        let Some(src_file) = file_map.get(&rel.from_file_id) else {
            continue;
        };
        let src_node_id = format!("file:{}", src_file.id);
        if node_ids.insert(src_node_id.clone()) {
            nodes.push(GraphNode {
                id: src_node_id.clone(),
                label: src_file.path.clone(),
                language: src_file.language.clone(),
                file_id: src_file.id,
            });
        }

        let target_node_id = format!("ext:{}", rel.target_label);
        if node_ids.insert(target_node_id.clone()) {
            nodes.push(GraphNode {
                id: target_node_id.clone(),
                label: rel.target_label.clone(),
                language: "external_or_module".to_string(),
                file_id: src_file.id,
            });
        }

        edges.push(GraphEdge {
            id: rel.id.to_string(),
            source: src_node_id,
            target: target_node_id,
            kind: rel.kind,
            confidence: rel.confidence,
            target_label: rel.target_label,
        });
    }

    Ok(Json(serde_json::json!({
        "nodes": nodes,
        "edges": edges,
        "note": "Graf ini menampilkan subset relasi impor/deklarasi yang berhasil diekstrak Tree-sitter (bukan dependency graph lengkap)."
    })))
}

async fn delete_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(project_id): Path<Uuid>,
) -> ApiResult<Json<serde_json::Value>> {
    let owner_id = extract_owner_id(&headers, &state.config.session_secret)?;
    let _ = state.db.get_project_by_owner(project_id, &owner_id).await?;
    let _ = state.db.mark_project_deleting(project_id, &owner_id).await?;

    let storage_path = state.config.storage_dir.join(project_id.to_string());
    let index_path = state.config.tantivy_dir.join(project_id.to_string());

    let mut storage_removed = true;
    if storage_path.exists() {
        storage_removed = fs::remove_dir_all(&storage_path).is_ok();
    }

    let mut index_removed = true;
    if index_path.exists() {
        index_removed = fs::remove_dir_all(&index_path).is_ok();
    }

    let db_removed = state
        .db
        .delete_project_by_owner(project_id, &owner_id)
        .await?;

    Ok(Json(serde_json::json!({
        "deleted": db_removed && storage_removed && index_removed,
        "details": {
            "database_removed": db_removed,
            "storage_removed": storage_removed,
            "index_removed": index_removed,
        }
    })))
}
