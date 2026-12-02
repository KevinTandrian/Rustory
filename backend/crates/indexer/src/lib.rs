use repomind_core::{AppError, CodeChunk, Relation, Result, SearchHit, Symbol};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use tantivy::collector::TopDocs;
use tantivy::query::QueryParser;
use tantivy::schema::{Field, NumericOptions, Schema, Value, STORED, STRING, TEXT};
use tantivy::{doc, Index, ReloadPolicy};
use tree_sitter::{Node, Parser};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct ParsedFileResult {
    pub symbols: Vec<Symbol>,
    pub relations: Vec<Relation>,
    pub chunks: Vec<(CodeChunk, String)>, // (chunk metadata, chunk text)
}

pub fn parse_and_chunk_file(
    project_id: Uuid,
    file_id: Uuid,
    path: &str,
    language: &str,
    source: &str,
) -> ParsedFileResult {
    let mut symbols = Vec::new();
    let mut relations = Vec::new();

    if matches!(language, "rust" | "typescript" | "javascript") {
        let _ = extract_with_tree_sitter(
            project_id,
            file_id,
            path,
            language,
            source,
            &mut symbols,
            &mut relations,
        );
    }

    let chunks = build_chunks(project_id, file_id, source, &symbols);
    ParsedFileResult {
        symbols,
        relations,
        chunks,
    }
}

fn extract_with_tree_sitter(
    project_id: Uuid,
    file_id: Uuid,
    path: &str,
    language: &str,
    source: &str,
    symbols: &mut Vec<Symbol>,
    relations: &mut Vec<Relation>,
) -> Result<()> {
    let mut parser = Parser::new();
    let ts_lang = match language {
        "rust" => tree_sitter_rust::LANGUAGE.into(),
        "typescript" => {
            if path.ends_with(".tsx") {
                tree_sitter_typescript::LANGUAGE_TSX.into()
            } else {
                tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
            }
        }
        "javascript" => tree_sitter_javascript::LANGUAGE.into(),
        _ => return Ok(()),
    };

    parser
        .set_language(&ts_lang)
        .map_err(|e| AppError::Internal(format!("Tree-sitter language error: {e}")))?;

    let Some(tree) = parser.parse(source, None) else {
        return Ok(());
    };

    let root = tree.root_node();
    let bytes = source.as_bytes();
    walk_node(
        root,
        bytes,
        project_id,
        file_id,
        language,
        symbols,
        relations,
    );
    Ok(())
}

fn walk_node(
    node: Node,
    source: &[u8],
    project_id: Uuid,
    file_id: Uuid,
    language: &str,
    symbols: &mut Vec<Symbol>,
    relations: &mut Vec<Relation>,
) {
    let kind = node.kind();

    match language {
        "rust" => match kind {
            "function_item" | "struct_item" | "enum_item" | "trait_item" | "impl_item" => {
                let name = node
                    .child_by_field_name("name")
                    .or_else(|| node.child_by_field_name("type"))
                    .and_then(|n| n.utf8_text(source).ok())
                    .unwrap_or("anonymous")
                    .to_string();
                let start_line = node.start_position().row as i32 + 1;
                let end_line = node.end_position().row as i32 + 1;
                let sig = first_line(node.utf8_text(source).unwrap_or(""));
                symbols.push(Symbol {
                    id: Uuid::new_v4(),
                    project_id,
                    file_id,
                    name,
                    kind: kind.replace("_item", ""),
                    start_line,
                    end_line,
                    signature: sig,
                });
            }
            "use_declaration" => {
                let text = node.utf8_text(source).unwrap_or("").trim().to_string();
                if !text.is_empty() {
                    relations.push(Relation {
                        id: Uuid::new_v4(),
                        project_id,
                        from_symbol_id: None,
                        to_symbol_id: None,
                        from_file_id: file_id,
                        to_file_id: None,
                        target_label: text,
                        kind: "imports".to_string(),
                        confidence: 0.75,
                        evidence_file_id: file_id,
                    });
                }
            }
            _ => {}
        },
        "typescript" | "javascript" => match kind {
            "function_declaration"
            | "class_declaration"
            | "interface_declaration"
            | "type_alias_declaration"
            | "method_definition" => {
                let name = node
                    .child_by_field_name("name")
                    .and_then(|n| n.utf8_text(source).ok())
                    .unwrap_or("anonymous")
                    .to_string();
                let start_line = node.start_position().row as i32 + 1;
                let end_line = node.end_position().row as i32 + 1;
                let sig = first_line(node.utf8_text(source).unwrap_or(""));
                symbols.push(Symbol {
                    id: Uuid::new_v4(),
                    project_id,
                    file_id,
                    name,
                    kind: kind
                        .replace("_declaration", "")
                        .replace("_definition", ""),
                    start_line,
                    end_line,
                    signature: sig,
                });
            }
            "import_statement" => {
                let target = node
                    .child_by_field_name("source")
                    .and_then(|n| n.utf8_text(source).ok())
                    .map(|s| s.trim_matches(|c| c == '\'' || c == '"').to_string())
                    .unwrap_or_else(|| first_line(node.utf8_text(source).unwrap_or("")));
                if !target.is_empty() {
                    relations.push(Relation {
                        id: Uuid::new_v4(),
                        project_id,
                        from_symbol_id: None,
                        to_symbol_id: None,
                        from_file_id: file_id,
                        to_file_id: None,
                        target_label: target,
                        kind: "imports".to_string(),
                        confidence: 0.8,
                        evidence_file_id: file_id,
                    });
                }
            }
            _ => {}
        },
        _ => {}
    }

    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_node(
            child, source, project_id, file_id, language, symbols, relations,
        );
    }
}

fn first_line(s: &str) -> String {
    s.lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(160)
        .collect()
}

fn build_chunks(
    project_id: Uuid,
    file_id: Uuid,
    source: &str,
    symbols: &[Symbol],
) -> Vec<(CodeChunk, String)> {
    let lines: Vec<&str> = source.lines().collect();
    if lines.is_empty() {
        return vec![];
    }

    let mut result = Vec::new();

    // Symbol-aligned chunks (capped at 80 lines per chunk)
    if !symbols.is_empty() {
        for sym in symbols {
            let start = (sym.start_line.max(1) - 1) as usize;
            let end = (sym.end_line as usize).min(lines.len());
            if start >= end {
                continue;
            }
            let chunk_end = end.min(start + 80);
            let text = lines[start..chunk_end].join("\n");
            result.push(make_chunk(
                project_id,
                file_id,
                start as i32 + 1,
                chunk_end as i32,
                text,
            ));
        }
    }

    // Fallback line-window chunks if no symbols or file is small/text
    if result.is_empty() {
        let window = 60usize;
        let overlap = 10usize;
        let mut idx = 0usize;
        while idx < lines.len() {
            let end = (idx + window).min(lines.len());
            let text = lines[idx..end].join("\n");
            result.push(make_chunk(
                project_id,
                file_id,
                idx as i32 + 1,
                end as i32,
                text,
            ));
            if end == lines.len() {
                break;
            }
            idx += window - overlap;
        }
    }

    result
}

fn make_chunk(
    project_id: Uuid,
    file_id: Uuid,
    start_line: i32,
    end_line: i32,
    text: String,
) -> (CodeChunk, String) {
    let id = Uuid::new_v4();
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    let content_hash = hex::encode(hasher.finalize());
    let chunk = CodeChunk {
        id,
        project_id,
        file_id,
        start_line,
        end_line,
        index_ref: id.to_string(),
        content_hash,
    };
    (chunk, text)
}

struct TantivyFields {
    chunk_id: Field,
    file_id: Field,
    path: Field,
    language: Field,
    symbols: Field,
    body: Field,
    start_line: Field,
    end_line: Field,
}

fn build_schema() -> (Schema, TantivyFields) {
    let mut builder = Schema::builder();
    let chunk_id = builder.add_text_field("chunk_id", STRING | STORED);
    let file_id = builder.add_text_field("file_id", STRING | STORED);
    let path = builder.add_text_field("path", TEXT | STORED);
    let language = builder.add_text_field("language", STRING | STORED);
    let symbols = builder.add_text_field("symbols", TEXT | STORED);
    let body = builder.add_text_field("body", TEXT | STORED);
    let num_opts = NumericOptions::default().set_indexed().set_stored();
    let start_line = builder.add_u64_field("start_line", num_opts.clone());
    let end_line = builder.add_u64_field("end_line", num_opts);
    let schema = builder.build();
    (
        schema,
        TantivyFields {
            chunk_id,
            file_id,
            path,
            language,
            symbols,
            body,
            start_line,
            end_line,
        },
    )
}

pub struct IndexDocumentInput {
    pub chunk_id: Uuid,
    pub file_id: Uuid,
    pub path: String,
    pub language: String,
    pub symbols: String,
    pub body: String,
    pub start_line: i32,
    pub end_line: i32,
}

pub fn write_project_index(index_dir: &Path, docs: &[IndexDocumentInput]) -> Result<()> {
    let tmp_dir = index_dir.with_extension("tmp");
    if tmp_dir.exists() {
        let _ = fs::remove_dir_all(&tmp_dir);
    }
    fs::create_dir_all(&tmp_dir)
        .map_err(|e| AppError::Internal(format!("Gagal membuat direktori Tantivy: {e}")))?;

    let (schema, fields) = build_schema();
    let index = Index::create_in_dir(&tmp_dir, schema)
        .map_err(|e| AppError::Internal(format!("Gagal membuat indeks Tantivy: {e}")))?;

    let mut writer = index
        .writer(25_000_000)
        .map_err(|e| AppError::Internal(format!("Gagal membuat writer Tantivy: {e}")))?;

    for d in docs {
        writer
            .add_document(doc!(
                fields.chunk_id => d.chunk_id.to_string(),
                fields.file_id => d.file_id.to_string(),
                fields.path => d.path.as_str(),
                fields.language => d.language.as_str(),
                fields.symbols => d.symbols.as_str(),
                fields.body => d.body.as_str(),
                fields.start_line => d.start_line.max(1) as u64,
                fields.end_line => d.end_line.max(1) as u64,
            ))
            .map_err(|e| AppError::Internal(format!("Gagal menambah dokumen Tantivy: {e}")))?;
    }

    writer
        .commit()
        .map_err(|e| AppError::Internal(format!("Gagal commit Tantivy: {e}")))?;
    drop(writer);
    drop(index);

    if index_dir.exists() {
        fs::remove_dir_all(index_dir)
            .map_err(|e| AppError::Internal(format!("Gagal membersihkan indeks lama: {e}")))?;
    }
    fs::rename(&tmp_dir, index_dir)
        .map_err(|e| AppError::Internal(format!("Gagal mempublikasikan indeks atomik: {e}")))?;

    Ok(())
}

pub fn search_project_index(
    index_dir: &Path,
    query_text: &str,
    limit: usize,
) -> Result<Vec<SearchHit>> {
    if !index_dir.exists() {
        return Ok(vec![]);
    }
    let clean_q = query_text.trim();
    if clean_q.is_empty() {
        return Ok(vec![]);
    }

    let (_, fields) = build_schema();
    let index = Index::open_in_dir(index_dir)
        .map_err(|e| AppError::Internal(format!("Gagal membuka indeks Tantivy: {e}")))?;
    let reader = index
        .reader_builder()
        .reload_policy(ReloadPolicy::OnCommitWithDelay)
        .try_into()
        .map_err(|e| AppError::Internal(format!("Gagal membuat reader Tantivy: {e}")))?;

    let searcher = reader.searcher();
    let query_parser =
        QueryParser::for_index(&index, vec![fields.path, fields.symbols, fields.body]);

    // Sanitize punctuation (e.g. quotes, ?, :) so natural-language questions match via BM25 OR-terms
    let sanitized: String = clean_q
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '/' || c == '.' {
                c
            } else {
                ' '
            }
        })
        .collect();
    let effective_q = sanitized.trim();
    if effective_q.is_empty() {
        return Ok(vec![]);
    }

    let (query, _) = query_parser.parse_query_lenient(effective_q);

    let top_docs = searcher
        .search(&query, &TopDocs::with_limit(limit))
        .map_err(|e| AppError::Internal(format!("Pencarian Tantivy gagal: {e}")))?;

    let mut hits = Vec::with_capacity(top_docs.len());
    for (score, doc_addr) in top_docs {
        let doc: tantivy::TantivyDocument = searcher
            .doc(doc_addr)
            .map_err(|e| AppError::Internal(format!("Gagal membaca dokumen Tantivy: {e}")))?;

        let chunk_id = doc
            .get_first(fields.chunk_id)
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
            .unwrap_or_else(Uuid::nil);
        let file_id = doc
            .get_first(fields.file_id)
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok())
            .unwrap_or_else(Uuid::nil);
        let path = doc
            .get_first(fields.path)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let language = doc
            .get_first(fields.language)
            .and_then(|v| v.as_str())
            .unwrap_or("text")
            .to_string();
        let body = doc
            .get_first(fields.body)
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let start_line = doc
            .get_first(fields.start_line)
            .and_then(|v| v.as_u64())
            .unwrap_or(1) as i32;
        let end_line = doc
            .get_first(fields.end_line)
            .and_then(|v| v.as_u64())
            .unwrap_or(1) as i32;

        let snippet: String = body.lines().take(12).collect::<Vec<_>>().join("\n");
        hits.push(SearchHit {
            chunk_id,
            file_id,
            path,
            language,
            start_line,
            end_line,
            snippet,
            score,
        });
    }

    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn parses_rust_symbols_and_imports() {
        let code = r#"
use std::collections::HashMap;

pub struct UserService {
    count: usize,
}

pub fn handle_request(id: u64) -> bool {
    id > 0
}
"#;
        let res = parse_and_chunk_file(Uuid::new_v4(), Uuid::new_v4(), "src/lib.rs", "rust", code);
        assert!(res.symbols.iter().any(|s| s.name == "UserService" && s.kind == "struct"));
        assert!(res.symbols.iter().any(|s| s.name == "handle_request" && s.kind == "function"));
        assert!(res.relations.iter().any(|r| r.kind == "imports"));
        assert!(!res.chunks.is_empty());
    }

    #[test]
    fn writes_and_searches_tantivy() {
        let dir = tempdir().unwrap();
        let idx_dir = dir.path().join("idx");
        let chunk_id = Uuid::new_v4();
        let file_id = Uuid::new_v4();

        write_project_index(
            &idx_dir,
            &[IndexDocumentInput {
                chunk_id,
                file_id,
                path: "src/auth.rs".into(),
                language: "rust".into(),
                symbols: "verify_token".into(),
                body: "pub fn verify_token(token: &str) -> bool { !token.is_empty() }".into(),
                start_line: 10,
                end_line: 12,
            }],
        )
        .unwrap();

        let hits = search_project_index(&idx_dir, "verify_token", 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].chunk_id, chunk_id);
        assert_eq!(hits[0].start_line, 10);

        let nl_hits =
            search_project_index(&idx_dir, "\"Bagaimana cara kerja verify_token?\"", 5).unwrap();
        assert_eq!(nl_hits.len(), 1);
        assert_eq!(nl_hits[0].chunk_id, chunk_id);
    }
}
