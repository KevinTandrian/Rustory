use regex::Regex;
use repomind_core::{AppConfig, AppError, Result};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use zip::ZipArchive;

#[derive(Debug, Clone)]
pub struct ExtractedFile {
    pub relative_path: String,
    pub language: String,
    pub size_bytes: u64,
    pub content_hash: String,
    pub excluded_reason: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ExtractionReport {
    pub total_entries: usize,
    pub files: Vec<ExtractedFile>,
    pub skipped_by_reason: BTreeMap<String, usize>,
}

const EXCLUDED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    "vendor",
    "__pycache__",
    ".venv",
    "venv",
    ".idea",
    ".vscode",
];

const BINARY_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "ico", "svg", "pdf", "zip", "tar", "gz", "7z", "rar",
    "exe", "dll", "so", "dylib", "bin", "wasm", "class", "jar", "pyc", "pyo", "o", "a", "lib",
    "mp3", "mp4", "wav", "avi", "mov", "ttf", "otf", "woff", "woff2", "eot", "sqlite", "db",
    "lockb",
];

/// Normalizes and validates a ZIP entry path to prevent ZIP slip / path traversal.
pub fn normalize_safe_path(raw: &str) -> Result<String> {
    if raw.contains('\0') {
        return Err(AppError::UnsafeArchive("Path mengandung null byte".into()));
    }
    let replaced = raw.replace('\\', "/");
    if replaced.starts_with('/') || (replaced.len() >= 2 && replaced.as_bytes()[1] == b':') {
        return Err(AppError::UnsafeArchive(format!(
            "Path absolut tidak diizinkan: {raw}"
        )));
    }

    let mut parts = Vec::new();
    for comp in Path::new(&replaced).components() {
        match comp {
            Component::Normal(os) => {
                let s = os.to_string_lossy();
                if s.is_empty() {
                    continue;
                }
                parts.push(s.to_string());
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(AppError::UnsafeArchive(format!(
                    "Path traversal terdeteksi: {raw}"
                )));
            }
        }
    }

    if parts.is_empty() {
        return Err(AppError::UnsafeArchive("Path entri kosong".into()));
    }
    if parts.len() > 20 {
        return Err(AppError::UnsafeArchive(
            "Kedalaman direktori melebihi batas aman (maks 20)".into(),
        ));
    }

    Ok(parts.join("/"))
}

pub fn detect_language(path: &str) -> &'static str {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "rs" => "rust",
        "ts" | "tsx" => "typescript",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "json" => "json",
        "toml" => "toml",
        "yaml" | "yml" => "yaml",
        "md" | "mdx" => "markdown",
        "sql" => "sql",
        "css" | "scss" => "css",
        "html" => "html",
        "py" => "python",
        "go" => "go",
        "sh" | "ps1" => "shell",
        _ => "text",
    }
}

fn is_excluded_dir(path: &str) -> bool {
    path.split('/')
        .any(|seg| EXCLUDED_DIRS.iter().any(|d| seg.eq_ignore_ascii_case(d)))
}

fn is_binary_extension(path: &str) -> bool {
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    BINARY_EXTENSIONS.iter().any(|b| b == &ext)
}

fn is_secret_filename(path: &str) -> bool {
    let name = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if name == ".env.example" || name == ".env.sample" || name == ".env.template" {
        return false;
    }
    name == ".env"
        || name.starts_with(".env.")
        || name.ends_with(".pem")
        || name.ends_with(".key")
        || name.ends_with(".p12")
        || name == "id_rsa"
        || name == "id_ed25519"
}

pub fn contains_secret_content(text: &str) -> bool {
    if text.contains("-----BEGIN") && text.contains("PRIVATE KEY-----") {
        return true;
    }
    let patterns = [
        r"AIza[0-9A-Za-z\-_]{30,}",
        r"AQ\.Ab[0-9A-Za-z\-_]{20,}",
        r"sk-[0-9A-Za-z]{20,}",
        r"ghp_[0-9A-Za-z]{25,}",
        r"xox[baprs]-[0-9A-Za-z\-]{10,}",
        r"AKIA[0-9A-Z]{16}",
        r"(postgres|mysql|mongodb|redis)://[^:\s]+:[^@\s]+@",
        r"Bearer\s+[0-9A-Za-z\-_\.]{20,}",
    ];
    for p in patterns {
        if let Ok(re) = Regex::new(p) {
            if re.is_match(text) {
                return true;
            }
        }
    }
    false
}

/// Redacts heuristic secrets from snippets before sending context to LLM.
pub fn redact_secrets(text: &str) -> String {
    let mut out = text.to_string();
    let patterns = [
        (r"AIza[0-9A-Za-z\-_]{30,}", "[REDACTED_GEMINI_OR_GOOGLE_KEY]"),
        (r"AQ\.Ab[0-9A-Za-z\-_]{20,}", "[REDACTED_GOOGLE_TOKEN]"),
        (r"sk-[0-9A-Za-z]{20,}", "[REDACTED_API_KEY]"),
        (r"ghp_[0-9A-Za-z]{25,}", "[REDACTED_GITHUB_TOKEN]"),
        (r"xox[baprs]-[0-9A-Za-z\-]{10,}", "[REDACTED_SLACK_TOKEN]"),
        (r"AKIA[0-9A-Z]{16}", "[REDACTED_AWS_KEY]"),
        (
            r"(postgres|mysql|mongodb|redis)://[^:\s]+:[^@\s]+@",
            "$1://[REDACTED_CREDENTIALS]@",
        ),
        (r"Bearer\s+[0-9A-Za-z\-_\.]{20,}", "Bearer [REDACTED_TOKEN]"),
    ];
    for (pat, replacement) in patterns {
        if let Ok(re) = Regex::new(pat) {
            out = re.replace_all(&out, replacement).to_string();
        }
    }
    out
}

/// Validates and safely extracts a ZIP archive into `dest_dir`.
pub fn extract_zip_safely(
    zip_path: &Path,
    dest_dir: &Path,
    config: &AppConfig,
) -> Result<ExtractionReport> {
    let meta = fs::metadata(zip_path)
        .map_err(|e| AppError::BadRequest(format!("Gagal membaca arsip ZIP: {e}")))?;
    if meta.len() as usize > config.max_zip_bytes {
        return Err(AppError::PayloadTooLarge(format!(
            "Ukuran ZIP melebihi batas {} MB",
            config.max_zip_bytes / (1024 * 1024)
        )));
    }

    let file = File::open(zip_path)
        .map_err(|e| AppError::BadRequest(format!("Gagal membuka arsip ZIP: {e}")))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| AppError::BadRequest(format!("Arsip ZIP rusak atau tidak valid: {e}")))?;

    let total_entries = archive.len();
    if total_entries == 0 {
        return Err(AppError::BadRequest("Arsip ZIP kosong".into()));
    }
    if total_entries > config.max_zip_entries {
        return Err(AppError::UnsafeArchive(format!(
            "Jumlah entri ZIP ({total_entries}) melebihi batas {}",
            config.max_zip_entries
        )));
    }

    // First pass: validate all entries before extracting anything.
    let mut validated_paths = Vec::with_capacity(total_entries);
    let mut total_uncompressed: u64 = 0;

    for i in 0..total_entries {
        let entry = archive
            .by_index(i)
            .map_err(|e| AppError::UnsafeArchive(format!("Entri ZIP rusak: {e}")))?;

        // Block symlinks (Unix file type 0o120000)
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170000) == 0o120000 {
                return Err(AppError::UnsafeArchive(format!(
                    "Symlink tidak diizinkan dalam arsip: {}",
                    entry.name()
                )));
            }
        }

        if entry.is_dir() {
            let _ = normalize_safe_path(entry.name())?;
            validated_paths.push(None);
            continue;
        }

        let safe_path = normalize_safe_path(entry.name())?;
        let uncompressed = entry.size();
        let compressed = entry.compressed_size();

        total_uncompressed = total_uncompressed
            .checked_add(uncompressed)
            .ok_or_else(|| AppError::UnsafeArchive("Overflow ukuran arsip".into()))?;

        if total_uncompressed > config.max_extracted_bytes {
            return Err(AppError::UnsafeArchive(format!(
                "Total ukuran ekstrak melebihi batas {} MB (indikasi ZIP bomb)",
                config.max_extracted_bytes / (1024 * 1024)
            )));
        }

        if compressed > 0 && uncompressed / compressed > config.max_compression_ratio {
            return Err(AppError::UnsafeArchive(format!(
                "Rasio kompresi mencurigakan pada {} (indikasi ZIP bomb)",
                safe_path
            )));
        }

        validated_paths.push(Some(safe_path));
    }

    // Detect optional single top-level root folder (common in GitHub ZIP exports)
    let file_paths: Vec<&str> = validated_paths.iter().flatten().map(|s| s.as_str()).collect();
    let common_prefix = detect_common_root(&file_paths);

    fs::create_dir_all(dest_dir)
        .map_err(|e| AppError::Internal(format!("Gagal membuat direktori ekstrak: {e}")))?;

    let mut extracted_files = Vec::new();
    let mut skipped_by_reason: BTreeMap<String, usize> = BTreeMap::new();

    for (i, maybe_path) in validated_paths.into_iter().enumerate() {
        let Some(raw_rel) = maybe_path else {
            continue;
        };

        let rel_path = if let Some(ref prefix) = common_prefix {
            raw_rel
                .strip_prefix(prefix)
                .unwrap_or(&raw_rel)
                .to_string()
        } else {
            raw_rel
        };
        if rel_path.is_empty() {
            continue;
        }

        let mut entry = archive
            .by_index(i)
            .map_err(|e| AppError::Internal(format!("Gagal membaca entri ZIP: {e}")))?;
        let declared_size = entry.size();

        if is_excluded_dir(&rel_path) {
            record_skip(&mut skipped_by_reason, "excluded_directory");
            extracted_files.push(skipped_record(rel_path, declared_size, "excluded_directory"));
            continue;
        }
        if is_binary_extension(&rel_path) {
            record_skip(&mut skipped_by_reason, "binary_file");
            extracted_files.push(skipped_record(rel_path, declared_size, "binary_file"));
            continue;
        }
        if is_secret_filename(&rel_path) {
            record_skip(&mut skipped_by_reason, "secret_file");
            extracted_files.push(skipped_record(rel_path, declared_size, "secret_file"));
            continue;
        }
        if declared_size as usize > config.max_text_file_bytes {
            record_skip(&mut skipped_by_reason, "file_too_large");
            extracted_files.push(skipped_record(rel_path, declared_size, "file_too_large"));
            continue;
        }

        // Read bounded bytes to protect against lying ZIP headers
        let mut buf = Vec::with_capacity(declared_size.min(config.max_text_file_bytes as u64) as usize);
        let max_read = config.max_text_file_bytes as u64 + 1;
        let mut limited = entry.by_ref().take(max_read);
        limited
            .read_to_end(&mut buf)
            .map_err(|e| AppError::UnsafeArchive(format!("Gagal membaca isi {rel_path}: {e}")))?;

        if buf.len() > config.max_text_file_bytes {
            record_skip(&mut skipped_by_reason, "file_too_large");
            extracted_files.push(skipped_record(rel_path, buf.len() as u64, "file_too_large"));
            continue;
        }

        // Reject binary content (null bytes or invalid UTF-8)
        if buf.contains(&0) {
            record_skip(&mut skipped_by_reason, "binary_content");
            extracted_files.push(skipped_record(rel_path, buf.len() as u64, "binary_content"));
            continue;
        }
        let Ok(text) = std::str::from_utf8(&buf) else {
            record_skip(&mut skipped_by_reason, "non_utf8");
            extracted_files.push(skipped_record(rel_path, buf.len() as u64, "non_utf8"));
            continue;
        };

        if contains_secret_content(text) {
            record_skip(&mut skipped_by_reason, "secret_detected");
            extracted_files.push(skipped_record(rel_path, buf.len() as u64, "secret_detected"));
            continue;
        }

        let target_path = safe_join(dest_dir, &rel_path)?;
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| AppError::Internal(format!("Gagal membuat direktori: {e}")))?;
        }
        let mut out = File::create(&target_path)
            .map_err(|e| AppError::Internal(format!("Gagal menulis file ekstrak: {e}")))?;
        out.write_all(&buf)
            .map_err(|e| AppError::Internal(format!("Gagal menulis isi file: {e}")))?;

        let mut hasher = Sha256::new();
        hasher.update(&buf);
        let hash = hex::encode(hasher.finalize());

        extracted_files.push(ExtractedFile {
            language: detect_language(&rel_path).to_string(),
            relative_path: rel_path,
            size_bytes: buf.len() as u64,
            content_hash: hash,
            excluded_reason: None,
        });
    }

    Ok(ExtractionReport {
        total_entries,
        files: extracted_files,
        skipped_by_reason,
    })
}

fn detect_common_root(paths: &[&str]) -> Option<String> {
    let first = paths.first()?;
    let (root, _) = first.split_once('/')?;
    let prefix = format!("{root}/");
    if paths.len() >= 1 && paths.iter().all(|p| p.starts_with(&prefix)) {
        Some(prefix)
    } else {
        None
    }
}

fn safe_join(base: &Path, rel: &str) -> Result<PathBuf> {
    let clean = normalize_safe_path(rel)?;
    Ok(base.join(clean))
}

fn record_skip(map: &mut BTreeMap<String, usize>, reason: &str) {
    *map.entry(reason.to_string()).or_insert(0) += 1;
}

fn skipped_record(path: String, size_bytes: u64, reason: &str) -> ExtractedFile {
    ExtractedFile {
        relative_path: path,
        language: "unknown".to_string(),
        size_bytes,
        content_hash: String::new(),
        excluded_reason: Some(reason.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn test_config() -> AppConfig {
        let mut cfg = AppConfig::from_env();
        cfg.max_zip_bytes = 5 * 1024 * 1024;
        cfg.max_extracted_bytes = 10 * 1024 * 1024;
        cfg.max_text_file_bytes = 1024 * 1024;
        cfg.max_zip_entries = 100;
        cfg.max_compression_ratio = 100;
        cfg
    }

    #[test]
    fn rejects_path_traversal() {
        assert!(normalize_safe_path("../etc/passwd").is_err());
        assert!(normalize_safe_path("src/../../secret.txt").is_err());
        assert!(normalize_safe_path("/etc/passwd").is_err());
        assert!(normalize_safe_path("C:\\Windows\\system32").is_err());
        assert_eq!(
            normalize_safe_path("repo-main/src/main.rs").unwrap(),
            "repo-main/src/main.rs"
        );
    }

    #[test]
    fn extracts_valid_and_skips_secrets() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("demo.zip");
        let extract_dir = dir.path().join("out");

        let f = File::create(&zip_path).unwrap();
        let mut zw = ZipWriter::new(f);
        let opts = SimpleFileOptions::default();

        zw.start_file("demo/src/main.rs", opts).unwrap();
        zw.write_all(b"fn main() { println!(\"hello\"); }").unwrap();

        zw.start_file("demo/.env", opts).unwrap();
        zw.write_all(b"GEMINI_API_KEY=secret").unwrap();

        zw.start_file("demo/node_modules/pkg/index.js", opts).unwrap();
        zw.write_all(b"module.exports = 1;").unwrap();

        zw.finish().unwrap();

        let report = extract_zip_safely(&zip_path, &extract_dir, &test_config()).unwrap();
        assert_eq!(report.files.len(), 3);
        let indexed: Vec<_> = report
            .files
            .iter()
            .filter(|f| f.excluded_reason.is_none())
            .collect();
        assert_eq!(indexed.len(), 1);
        assert_eq!(indexed[0].relative_path, "src/main.rs");
        assert!(extract_dir.join("src/main.rs").exists());
        assert!(!extract_dir.join(".env").exists());
    }

    #[test]
    fn rejects_zip_slip_entry() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("evil.zip");
        let extract_dir = dir.path().join("out");

        let f = File::create(&zip_path).unwrap();
        let mut zw = ZipWriter::new(f);
        let opts = SimpleFileOptions::default();
        zw.start_file("../../evil.txt", opts).unwrap();
        zw.write_all(b"pwned").unwrap();
        zw.finish().unwrap();

        let res = extract_zip_safely(&zip_path, &extract_dir, &test_config());
        assert!(matches!(res, Err(AppError::UnsafeArchive(_))));
    }

    #[test]
    fn detects_and_redacts_extended_secret_patterns() {
        let sample = "url=postgres://admin:supersecret@db.local:5432/app\ntoken=AQ.Ab8RN6I7k8ZruD9-AufIlbTduvDpylu";
        assert!(contains_secret_content(sample));
        let redacted = redact_secrets(sample);
        assert!(!redacted.contains("supersecret"));
        assert!(!redacted.contains("AQ.Ab8RN6"));
        assert!(redacted.contains("[REDACTED_CREDENTIALS]"));
        assert!(redacted.contains("[REDACTED_GOOGLE_TOKEN]"));
    }
}
