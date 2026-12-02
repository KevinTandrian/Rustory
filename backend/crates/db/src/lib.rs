use chrono::{DateTime, Utc};
use repomind_core::{
    AppError, ChatMode, Citation, CodeChunk, CodeFile, IndexJob, Project, Relation, Result,
    Symbol, UnderstandLesson,
};
use serde_json::Value;
use sqlx::{postgres::PgPoolOptions, FromRow, PgPool};
use uuid::Uuid;

#[derive(Clone)]
pub struct Database {
    pool: PgPool,
}

#[derive(Debug, FromRow)]
struct ProjectRow {
    id: Uuid,
    owner_id: String,
    name: String,
    source_type: String,
    status: String,
    limitations_note: Option<String>,
    created_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

impl From<ProjectRow> for Project {
    fn from(r: ProjectRow) -> Self {
        Self {
            id: r.id,
            owner_id: r.owner_id,
            name: r.name,
            source_type: r.source_type,
            status: r.status,
            limitations_note: r.limitations_note,
            created_at: r.created_at,
            expires_at: r.expires_at,
        }
    }
}

#[derive(Debug, FromRow)]
struct IndexJobRow {
    id: Uuid,
    project_id: Uuid,
    status: String,
    stage: String,
    started_at: Option<DateTime<Utc>>,
    finished_at: Option<DateTime<Utc>>,
    error_code: Option<String>,
    error_message: Option<String>,
    stats_json: Value,
    created_at: DateTime<Utc>,
}

impl From<IndexJobRow> for IndexJob {
    fn from(r: IndexJobRow) -> Self {
        Self {
            id: r.id,
            project_id: r.project_id,
            status: r.status,
            stage: r.stage,
            started_at: r.started_at,
            finished_at: r.finished_at,
            error_code: r.error_code,
            error_message: r.error_message,
            stats_json: r.stats_json,
            created_at: r.created_at,
        }
    }
}

#[derive(Debug, FromRow)]
struct CodeFileRow {
    id: Uuid,
    project_id: Uuid,
    path: String,
    language: String,
    size_bytes: i64,
    content_hash: String,
    indexed_at: Option<DateTime<Utc>>,
    excluded_reason: Option<String>,
}

impl From<CodeFileRow> for CodeFile {
    fn from(r: CodeFileRow) -> Self {
        Self {
            id: r.id,
            project_id: r.project_id,
            path: r.path,
            language: r.language,
            size_bytes: r.size_bytes,
            content_hash: r.content_hash,
            indexed_at: r.indexed_at,
            excluded_reason: r.excluded_reason,
        }
    }
}

#[derive(Debug, FromRow)]
struct CodeChunkRow {
    id: Uuid,
    project_id: Uuid,
    file_id: Uuid,
    start_line: i32,
    end_line: i32,
    index_ref: String,
    content_hash: String,
}

impl From<CodeChunkRow> for CodeChunk {
    fn from(r: CodeChunkRow) -> Self {
        Self {
            id: r.id,
            project_id: r.project_id,
            file_id: r.file_id,
            start_line: r.start_line,
            end_line: r.end_line,
            index_ref: r.index_ref,
            content_hash: r.content_hash,
        }
    }
}

#[derive(Debug, FromRow)]
struct SymbolRow {
    id: Uuid,
    project_id: Uuid,
    file_id: Uuid,
    name: String,
    kind: String,
    start_line: i32,
    end_line: i32,
    signature: String,
}

impl From<SymbolRow> for Symbol {
    fn from(r: SymbolRow) -> Self {
        Self {
            id: r.id,
            project_id: r.project_id,
            file_id: r.file_id,
            name: r.name,
            kind: r.kind,
            start_line: r.start_line,
            end_line: r.end_line,
            signature: r.signature,
        }
    }
}

#[derive(Debug, FromRow)]
struct RelationRow {
    id: Uuid,
    project_id: Uuid,
    from_symbol_id: Option<Uuid>,
    to_symbol_id: Option<Uuid>,
    from_file_id: Uuid,
    to_file_id: Option<Uuid>,
    target_label: String,
    kind: String,
    confidence: f32,
    evidence_file_id: Uuid,
}

impl From<RelationRow> for Relation {
    fn from(r: RelationRow) -> Self {
        Self {
            id: r.id,
            project_id: r.project_id,
            from_symbol_id: r.from_symbol_id,
            to_symbol_id: r.to_symbol_id,
            from_file_id: r.from_file_id,
            to_file_id: r.to_file_id,
            target_label: r.target_label,
            kind: r.kind,
            confidence: r.confidence,
            evidence_file_id: r.evidence_file_id,
        }
    }
}

impl Database {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(database_url)
            .await
            .map_err(|e| AppError::Internal(format!("Gagal koneksi PostgreSQL: {e}")))?;
        Ok(Self { pool })
    }

    pub async fn migrate(&self) -> Result<()> {
        sqlx::migrate!("../../../migrations")
            .run(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("Gagal migrasi database: {e}")))?;
        Ok(())
    }

    pub async fn health_check(&self) -> Result<()> {
        sqlx::query("SELECT 1")
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(format!("DB health check gagal: {e}")))?;
        Ok(())
    }

    pub async fn create_project_with_job(
        &self,
        project_id: Uuid,
        owner_id: &str,
        name: &str,
        expires_at: DateTime<Utc>,
    ) -> Result<(Project, IndexJob)> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        let project = sqlx::query_as::<_, ProjectRow>(
            r#"
            INSERT INTO projects (id, owner_id, name, source_type, status, expires_at)
            VALUES ($1, $2, $3, 'zip', 'indexing', $4)
            RETURNING id, owner_id, name, source_type, status, limitations_note, created_at, expires_at
            "#,
        )
        .bind(project_id)
        .bind(owner_id)
        .bind(name)
        .bind(expires_at)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        let job_id = Uuid::new_v4();
        let job = sqlx::query_as::<_, IndexJobRow>(
            r#"
            INSERT INTO index_jobs (id, project_id, status, stage)
            VALUES ($1, $2, 'queued', 'validating')
            RETURNING id, project_id, status, stage, started_at, finished_at, error_code, error_message, stats_json, created_at
            "#,
        )
        .bind(job_id)
        .bind(project_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        Ok((project.into(), job.into()))
    }

    pub async fn list_projects_by_owner(
        &self,
        owner_id: &str,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<Project>> {
        let rows = sqlx::query_as::<_, ProjectRow>(
            r#"
            SELECT id, owner_id, name, source_type, status, limitations_note, created_at, expires_at
            FROM projects
            WHERE owner_id = $1 AND status <> 'deleting'
            ORDER BY created_at DESC
            LIMIT $2 OFFSET $3
            "#,
        )
        .bind(owner_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn get_project_by_owner(&self, project_id: Uuid, owner_id: &str) -> Result<Project> {
        let row = sqlx::query_as::<_, ProjectRow>(
            r#"
            SELECT id, owner_id, name, source_type, status, limitations_note, created_at, expires_at
            FROM projects
            WHERE id = $1 AND owner_id = $2
            "#,
        )
        .bind(project_id)
        .bind(owner_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Project tidak ditemukan".into()))?;

        Ok(row.into())
    }

    pub async fn delete_project_by_owner(&self, project_id: Uuid, owner_id: &str) -> Result<bool> {
        let res = sqlx::query("DELETE FROM projects WHERE id = $1 AND owner_id = $2")
            .bind(project_id)
            .bind(owner_id)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn mark_project_deleting(&self, project_id: Uuid, owner_id: &str) -> Result<bool> {
        let res = sqlx::query(
            "UPDATE projects SET status = 'deleting' WHERE id = $1 AND owner_id = $2",
        )
        .bind(project_id)
        .bind(owner_id)
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(res.rows_affected() > 0)
    }

    pub async fn is_project_deleting_or_missing(&self, project_id: Uuid) -> Result<bool> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT status FROM projects WHERE id = $1")
                .bind(project_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(match row {
            None => true,
            Some((status,)) => status == "deleting",
        })
    }

    pub async fn count_active_projects_by_owner(&self, owner_id: &str) -> Result<i64> {
        let (count,): (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM projects WHERE owner_id = $1 AND status <> 'deleting'",
        )
        .bind(owner_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(count)
    }

    pub async fn project_exists(&self, project_id: Uuid) -> Result<bool> {
        let row: Option<(String,)> =
            sqlx::query_as("SELECT status FROM projects WHERE id = $1")
                .bind(project_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(matches!(row, Some((s,)) if s != "deleting"))
    }

    pub async fn list_expired_project_ids(&self) -> Result<Vec<Uuid>> {
        let rows: Vec<(Uuid,)> =
            sqlx::query_as("SELECT id FROM projects WHERE expires_at < NOW()")
                .fetch_all(&self.pool)
                .await
                .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(rows.into_iter().map(|r| r.0).collect())
    }

    pub async fn delete_project_internal(&self, project_id: Uuid) -> Result<()> {
        sqlx::query("DELETE FROM projects WHERE id = $1")
            .bind(project_id)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(())
    }

    pub async fn claim_next_queued_job(&self) -> Result<Option<IndexJob>> {
        let row = sqlx::query_as::<_, IndexJobRow>(
            r#"
            UPDATE index_jobs
            SET status = 'processing', started_at = NOW(), stage = 'extracting'
            WHERE id = (
                SELECT j.id FROM index_jobs j
                JOIN projects p ON p.id = j.project_id
                WHERE j.status = 'queued' AND p.status <> 'deleting'
                ORDER BY j.created_at ASC
                FOR UPDATE OF j SKIP LOCKED
                LIMIT 1
            )
            RETURNING id, project_id, status, stage, started_at, finished_at, error_code, error_message, stats_json, created_at
            "#,
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        Ok(row.map(Into::into))
    }

    pub async fn get_job_for_owner(
        &self,
        project_id: Uuid,
        job_id: Uuid,
        owner_id: &str,
    ) -> Result<IndexJob> {
        let row = sqlx::query_as::<_, IndexJobRow>(
            r#"
            SELECT j.id, j.project_id, j.status, j.stage, j.started_at, j.finished_at, j.error_code, j.error_message, j.stats_json, j.created_at
            FROM index_jobs j
            JOIN projects p ON p.id = j.project_id
            WHERE j.id = $1 AND j.project_id = $2 AND p.owner_id = $3
            "#,
        )
        .bind(job_id)
        .bind(project_id)
        .bind(owner_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("Job indexing tidak ditemukan".into()))?;

        Ok(row.into())
    }

    pub async fn get_latest_job_for_project(&self, project_id: Uuid) -> Result<Option<IndexJob>> {
        let row = sqlx::query_as::<_, IndexJobRow>(
            r#"
            SELECT id, project_id, status, stage, started_at, finished_at, error_code, error_message, stats_json, created_at
            FROM index_jobs
            WHERE project_id = $1
            ORDER BY created_at DESC
            LIMIT 1
            "#,
        )
        .bind(project_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        Ok(row.map(Into::into))
    }

    pub async fn update_job_stage(&self, job_id: Uuid, stage: &str) -> Result<()> {
        sqlx::query("UPDATE index_jobs SET stage = $2 WHERE id = $1")
            .bind(job_id)
            .bind(stage)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(())
    }

    pub async fn complete_job(
        &self,
        job_id: Uuid,
        project_id: Uuid,
        job_status: &str,
        project_status: &str,
        limitations_note: &str,
        stats_json: Value,
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        sqlx::query(
            r#"
            UPDATE index_jobs
            SET status = $2, stage = 'done', finished_at = NOW(), stats_json = $3
            WHERE id = $1
            "#,
        )
        .bind(job_id)
        .bind(job_status)
        .bind(stats_json)
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        sqlx::query(
            "UPDATE projects SET status = $2, limitations_note = $3 WHERE id = $1",
        )
        .bind(project_id)
        .bind(project_status)
        .bind(limitations_note)
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(())
    }

    pub async fn fail_job(
        &self,
        job_id: Uuid,
        project_id: Uuid,
        error_code: &str,
        error_message: &str,
    ) -> Result<()> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        sqlx::query(
            r#"
            UPDATE index_jobs
            SET status = 'failed', stage = 'done', finished_at = NOW(), error_code = $2, error_message = $3
            WHERE id = $1
            "#,
        )
        .bind(job_id)
        .bind(error_code)
        .bind(error_message)
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        sqlx::query("UPDATE projects SET status = 'failed' WHERE id = $1")
            .bind(project_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(())
    }

    pub async fn insert_code_files(&self, files: &[CodeFile]) -> Result<()> {
        for f in files {
            sqlx::query(
                r#"
                INSERT INTO code_files (id, project_id, path, language, size_bytes, content_hash, indexed_at, excluded_reason)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                ON CONFLICT (project_id, path) DO UPDATE
                SET language = EXCLUDED.language,
                    size_bytes = EXCLUDED.size_bytes,
                    content_hash = EXCLUDED.content_hash,
                    indexed_at = EXCLUDED.indexed_at,
                    excluded_reason = EXCLUDED.excluded_reason
                "#,
            )
            .bind(f.id)
            .bind(f.project_id)
            .bind(&f.path)
            .bind(&f.language)
            .bind(f.size_bytes)
            .bind(&f.content_hash)
            .bind(f.indexed_at)
            .bind(&f.excluded_reason)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        }
        Ok(())
    }

    pub async fn insert_symbols(&self, symbols: &[Symbol]) -> Result<()> {
        for s in symbols {
            sqlx::query(
                r#"
                INSERT INTO symbols (id, project_id, file_id, name, kind, start_line, end_line, signature)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                "#,
            )
            .bind(s.id)
            .bind(s.project_id)
            .bind(s.file_id)
            .bind(&s.name)
            .bind(&s.kind)
            .bind(s.start_line)
            .bind(s.end_line)
            .bind(&s.signature)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        }
        Ok(())
    }

    pub async fn insert_relations(&self, relations: &[Relation]) -> Result<()> {
        for r in relations {
            sqlx::query(
                r#"
                INSERT INTO relations (id, project_id, from_symbol_id, to_symbol_id, from_file_id, to_file_id, target_label, kind, confidence, evidence_file_id)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
                "#,
            )
            .bind(r.id)
            .bind(r.project_id)
            .bind(r.from_symbol_id)
            .bind(r.to_symbol_id)
            .bind(r.from_file_id)
            .bind(r.to_file_id)
            .bind(&r.target_label)
            .bind(&r.kind)
            .bind(r.confidence)
            .bind(r.evidence_file_id)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        }
        Ok(())
    }

    pub async fn insert_chunks(&self, chunks: &[CodeChunk]) -> Result<()> {
        for c in chunks {
            sqlx::query(
                r#"
                INSERT INTO code_chunks (id, project_id, file_id, start_line, end_line, index_ref, content_hash)
                VALUES ($1, $2, $3, $4, $5, $6, $7)
                "#,
            )
            .bind(c.id)
            .bind(c.project_id)
            .bind(c.file_id)
            .bind(c.start_line)
            .bind(c.end_line)
            .bind(&c.index_ref)
            .bind(&c.content_hash)
            .execute(&self.pool)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        }
        Ok(())
    }

    pub async fn list_project_files(&self, project_id: Uuid) -> Result<Vec<CodeFile>> {
        let rows = sqlx::query_as::<_, CodeFileRow>(
            r#"
            SELECT id, project_id, path, language, size_bytes, content_hash, indexed_at, excluded_reason
            FROM code_files
            WHERE project_id = $1
            ORDER BY path ASC
            "#,
        )
        .bind(project_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn get_project_file(&self, project_id: Uuid, file_id: Uuid) -> Result<CodeFile> {
        let row = sqlx::query_as::<_, CodeFileRow>(
            r#"
            SELECT id, project_id, path, language, size_bytes, content_hash, indexed_at, excluded_reason
            FROM code_files
            WHERE project_id = $1 AND id = $2
            "#,
        )
        .bind(project_id)
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?
        .ok_or_else(|| AppError::NotFound("File tidak ditemukan pada project ini".into()))?;

        Ok(row.into())
    }

    pub async fn list_file_symbols(&self, project_id: Uuid, file_id: Uuid) -> Result<Vec<Symbol>> {
        let rows = sqlx::query_as::<_, SymbolRow>(
            r#"
            SELECT id, project_id, file_id, name, kind, start_line, end_line, signature
            FROM symbols
            WHERE project_id = $1 AND file_id = $2
            ORDER BY start_line ASC
            "#,
        )
        .bind(project_id)
        .bind(file_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn get_chunks_by_ids(
        &self,
        project_id: Uuid,
        chunk_ids: &[Uuid],
    ) -> Result<Vec<CodeChunk>> {
        if chunk_ids.is_empty() {
            return Ok(vec![]);
        }
        let rows = sqlx::query_as::<_, CodeChunkRow>(
            r#"
            SELECT id, project_id, file_id, start_line, end_line, index_ref, content_hash
            FROM code_chunks
            WHERE project_id = $1 AND id = ANY($2)
            "#,
        )
        .bind(project_id)
        .bind(chunk_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn list_project_relations(
        &self,
        project_id: Uuid,
        limit: i64,
    ) -> Result<Vec<Relation>> {
        let rows = sqlx::query_as::<_, RelationRow>(
            r#"
            SELECT id, project_id, from_symbol_id, to_symbol_id, from_file_id, to_file_id, target_label, kind, confidence, evidence_file_id
            FROM relations
            WHERE project_id = $1
            LIMIT $2
            "#,
        )
        .bind(project_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn create_or_get_conversation(
        &self,
        project_id: Uuid,
        owner_id: &str,
        mode: &ChatMode,
        conversation_id: Option<Uuid>,
    ) -> Result<Uuid> {
        if let Some(cid) = conversation_id {
            let exists: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM conversations WHERE id = $1 AND project_id = $2 AND owner_id = $3",
            )
            .bind(cid)
            .bind(project_id)
            .bind(owner_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

            if let Some((id,)) = exists {
                return Ok(id);
            }
        }

        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO conversations (id, project_id, owner_id, mode) VALUES ($1, $2, $3, $4)",
        )
        .bind(id)
        .bind(project_id)
        .bind(owner_id)
        .bind(mode.as_str())
        .execute(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(id)
    }

    pub async fn save_chat_turn(
        &self,
        conversation_id: Uuid,
        question: &str,
        answer: &str,
        structured_lesson: Option<&UnderstandLesson>,
        provider_ref: &str,
        citations: &[Citation],
    ) -> Result<Uuid> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;

        let user_msg_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO messages (id, conversation_id, role, body) VALUES ($1, $2, 'user', $3)",
        )
        .bind(user_msg_id)
        .bind(conversation_id)
        .bind(question)
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        let assistant_msg_id = Uuid::new_v4();
        let lesson_json = structured_lesson
            .map(|l| serde_json::to_value(l))
            .transpose()
            .map_err(|e| AppError::Internal(e.to_string()))?;

        sqlx::query(
            r#"
            INSERT INTO messages (id, conversation_id, role, body, structured_json, provider_ref)
            VALUES ($1, $2, 'assistant', $3, $4, $5)
            "#,
        )
        .bind(assistant_msg_id)
        .bind(conversation_id)
        .bind(answer)
        .bind(lesson_json)
        .bind(provider_ref)
        .execute(&mut *tx)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;

        for c in citations {
            sqlx::query(
                r#"
                INSERT INTO citations (id, message_id, chunk_id, file_id, start_line, end_line)
                VALUES ($1, $2, $3, $4, $5, $6)
                "#,
            )
            .bind(c.id)
            .bind(assistant_msg_id)
            .bind(c.chunk_id)
            .bind(c.file_id)
            .bind(c.start_line)
            .bind(c.end_line)
            .execute(&mut *tx)
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        }

        tx.commit()
            .await
            .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(assistant_msg_id)
    }

    pub async fn list_recent_messages(
        &self,
        conversation_id: Uuid,
        limit: i64,
    ) -> Result<Vec<(String, String)>> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            r#"
            SELECT role, body
            FROM (
                SELECT role, body, created_at
                FROM messages
                WHERE conversation_id = $1
                ORDER BY created_at DESC
                LIMIT $2
            ) sub
            ORDER BY created_at ASC
            "#,
        )
        .bind(conversation_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(rows)
    }

    pub async fn list_primary_code_chunks(
        &self,
        project_id: Uuid,
        limit: i64,
    ) -> Result<Vec<(Uuid, Uuid, String, String, i32, i32)>> {
        let rows: Vec<(Uuid, Uuid, String, String, i32, i32)> = sqlx::query_as(
            r#"
            SELECT c.id, c.file_id, f.path, f.language, c.start_line, c.end_line
            FROM code_chunks c
            JOIN code_files f ON f.id = c.file_id
            WHERE c.project_id = $1 AND f.excluded_reason IS NULL
            ORDER BY
                CASE WHEN f.language IN ('rust', 'typescript', 'javascript', 'python', 'go') THEN 0 ELSE 1 END,
                f.path ASC,
                c.start_line ASC
            LIMIT $2
            "#,
        )
        .bind(project_id)
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
        Ok(rows)
    }
}
