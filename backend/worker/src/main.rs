use chrono::Utc;
use repomind_core::{AppConfig, CodeFile, IndexJob, IndexStats};
use repomind_db::Database;
use repomind_indexer::{parse_and_chunk_file, write_project_index, IndexDocumentInput};
use repomind_ingestion::extract_zip_safely;
use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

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

    tracing::info!("RepoMind Worker berjalan. Menunggu job indexing...");

    let mut cleanup_counter: u64 = 0;

    loop {
        match db.claim_next_queued_job().await {
            Ok(Some(job)) => {
                tracing::info!(job_id = %job.id, project_id = %job.project_id, "Memproses job indexing");
                if let Err(err) = process_job(&db, &config, &job).await {
                    tracing::error!(job_id = %job.id, error = %err, "Job indexing gagal");
                    let _ = db
                        .fail_job(job.id, job.project_id, err.code(), &err.to_string())
                        .await;
                }
            }
            Ok(None) => {
                tokio::time::sleep(Duration::from_millis(800)).await;
            }
            Err(err) => {
                tracing::error!(error = %err, "Gagal mengambil job dari database");
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
        }

        cleanup_counter += 1;
        if cleanup_counter % 75 == 0 {
            if let Err(e) = cleanup_expired_projects(&db, &config).await {
                tracing::warn!(error = %e, "Gagal membersihkan project kedaluwarsa");
            }
        }
    }
}

async fn process_job(
    db: &Database,
    config: &AppConfig,
    job: &IndexJob,
) -> repomind_core::Result<()> {
    let project_storage = config.storage_dir.join(job.project_id.to_string());
    let zip_path = project_storage.join("archive.zip");
    let src_dir = project_storage.join("src");
    let index_dir = config.tantivy_dir.join(job.project_id.to_string());

    // 1. Extract safely
    let report = extract_zip_safely(&zip_path, &src_dir, config)?;
    // Remove raw zip archive after extraction to minimize retained artifacts
    let _ = fs::remove_file(&zip_path);

    db.update_job_stage(job.id, "scanning").await?;

    let now = Utc::now();
    let mut code_files = Vec::with_capacity(report.files.len());
    let mut file_id_by_path = std::collections::HashMap::new();
    let mut languages_detected: BTreeMap<String, usize> = BTreeMap::new();

    for ef in &report.files {
        let fid = Uuid::new_v4();
        if ef.excluded_reason.is_none() {
            *languages_detected.entry(ef.language.clone()).or_insert(0) += 1;
            file_id_by_path.insert(ef.relative_path.clone(), fid);
        }
        code_files.push(CodeFile {
            id: fid,
            project_id: job.project_id,
            path: ef.relative_path.clone(),
            language: ef.language.clone(),
            size_bytes: ef.size_bytes as i64,
            content_hash: ef.content_hash.clone(),
            indexed_at: if ef.excluded_reason.is_none() {
                Some(now)
            } else {
                None
            },
            excluded_reason: ef.excluded_reason.clone(),
        });
    }

    db.insert_code_files(&code_files).await?;
    db.update_job_stage(job.id, "parsing").await?;

    let mut all_symbols = Vec::new();
    let mut all_relations = Vec::new();
    let mut all_chunks = Vec::new();
    let mut tantivy_docs = Vec::new();
    let mut skipped_by_reason = report.skipped_by_reason;
    let mut parse_timeouts = 0usize;

    for cf in code_files.iter().filter(|f| f.excluded_reason.is_none()) {
        if db.is_project_deleting_or_missing(job.project_id).await? {
            let _ = fs::remove_dir_all(&project_storage);
            let _ = fs::remove_dir_all(&index_dir);
            return Ok(());
        }

        let full_path = src_dir.join(&cf.path);
        let Ok(content) = fs::read_to_string(&full_path) else {
            continue;
        };

        let pid = job.project_id;
        let fid = cf.id;
        let path_clone = cf.path.clone();
        let lang_clone = cf.language.clone();

        let parse_res = tokio::time::timeout(
            Duration::from_secs(5),
            tokio::task::spawn_blocking(move || {
                parse_and_chunk_file(pid, fid, &path_clone, &lang_clone, &content)
            }),
        )
        .await;

        let parsed = match parse_res {
            Ok(Ok(p)) => p,
            Ok(Err(_)) | Err(_) => {
                tracing::warn!(project_id = %job.project_id, path = %cf.path, "Timeout/gagal parsing file, dilewati");
                *skipped_by_reason.entry("parse_timeout".to_string()).or_insert(0) += 1;
                parse_timeouts += 1;
                continue;
            }
        };

        let symbol_names: String = parsed
            .symbols
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>()
            .join(" ");

        for (chunk, text) in parsed.chunks {
            tantivy_docs.push(IndexDocumentInput {
                chunk_id: chunk.id,
                file_id: cf.id,
                path: cf.path.clone(),
                language: cf.language.clone(),
                symbols: symbol_names.clone(),
                body: text,
                start_line: chunk.start_line,
                end_line: chunk.end_line,
            });
            all_chunks.push(chunk);
        }

        all_symbols.extend(parsed.symbols);
        all_relations.extend(parsed.relations);
    }

    if db.is_project_deleting_or_missing(job.project_id).await? {
        let _ = fs::remove_dir_all(&project_storage);
        let _ = fs::remove_dir_all(&index_dir);
        return Ok(());
    }

    db.update_job_stage(job.id, "indexing").await?;
    write_project_index(&index_dir, &tantivy_docs)?;

    if db.is_project_deleting_or_missing(job.project_id).await? {
        let _ = fs::remove_dir_all(&project_storage);
        let _ = fs::remove_dir_all(&index_dir);
        return Ok(());
    }

    db.insert_symbols(&all_symbols).await?;
    db.insert_relations(&all_relations).await?;
    db.insert_chunks(&all_chunks).await?;

    let files_indexed = code_files
        .iter()
        .filter(|f| f.excluded_reason.is_none())
        .count()
        .saturating_sub(parse_timeouts);
    let files_skipped = code_files.len().saturating_sub(files_indexed);

    let stats = IndexStats {
        total_entries: report.total_entries,
        files_indexed,
        files_skipped,
        symbols_extracted: all_symbols.len(),
        relations_extracted: all_relations.len(),
        chunks_created: all_chunks.len(),
        skipped_by_reason,
        languages_detected,
    };

    let (job_status, project_status) = if files_skipped > 0 {
        ("partial", "partial")
    } else {
        ("completed", "ready")
    };

    let limitations_note = format!(
        "Parsing struktural Tree-sitter aktif untuk Rust & TypeScript/JavaScript; bahasa lain diindeks sebagai teks. {} file dilewati sesuai kebijakan keamanan/ukuran.",
        files_skipped
    );

    let stats_json = serde_json::to_value(&stats)
        .map_err(|e| repomind_core::AppError::Internal(e.to_string()))?;

    db.complete_job(
        job.id,
        job.project_id,
        job_status,
        project_status,
        &limitations_note,
        stats_json,
    )
    .await?;

    tracing::info!(
        job_id = %job.id,
        files_indexed = files_indexed,
        files_skipped = files_skipped,
        symbols = all_symbols.len(),
        "Job indexing selesai"
    );

    Ok(())
}

async fn cleanup_expired_projects(
    db: &Database,
    config: &AppConfig,
) -> repomind_core::Result<()> {
    let expired = db.list_expired_project_ids().await?;
    for pid in expired {
        let storage_path = config.storage_dir.join(pid.to_string());
        let index_path = config.tantivy_dir.join(pid.to_string());
        if storage_path.exists() {
            let _ = fs::remove_dir_all(&storage_path);
        }
        if index_path.exists() {
            let _ = fs::remove_dir_all(&index_path);
        }
        db.delete_project_internal(pid).await?;
        tracing::info!(project_id = %pid, "Project kedaluwarsa dihapus otomatis");
    }

    // Clean up any orphaned directories left by interrupted deletes/jobs
    for base_dir in [&config.storage_dir, &config.tantivy_dir] {
        if let Ok(entries) = fs::read_dir(base_dir) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if let Ok(pid) = Uuid::parse_str(name) {
                        if matches!(db.project_exists(pid).await, Ok(false)) {
                            let _ = fs::remove_dir_all(entry.path());
                            tracing::info!(project_id = %pid, "Direktori yatim dibersihkan");
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
