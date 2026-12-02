-- RepoMind AI Initial Schema (MVP)

CREATE EXTENSION IF NOT EXISTS "uuid-ossp";

CREATE TABLE IF NOT EXISTS projects (
    id UUID PRIMARY KEY,
    owner_id TEXT NOT NULL,
    name TEXT NOT NULL,
    source_type TEXT NOT NULL DEFAULT 'zip',
    status TEXT NOT NULL DEFAULT 'uploading',
    limitations_note TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_projects_owner_id ON projects (owner_id);
CREATE INDEX IF NOT EXISTS idx_projects_expires_at ON projects (expires_at);

CREATE TABLE IF NOT EXISTS index_jobs (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    status TEXT NOT NULL DEFAULT 'queued',
    stage TEXT NOT NULL DEFAULT 'validating',
    started_at TIMESTAMPTZ,
    finished_at TIMESTAMPTZ,
    error_code TEXT,
    error_message TEXT,
    stats_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_index_jobs_project_id ON index_jobs (project_id);
CREATE INDEX IF NOT EXISTS idx_index_jobs_status ON index_jobs (status);

CREATE TABLE IF NOT EXISTS code_files (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    language TEXT NOT NULL DEFAULT 'unknown',
    size_bytes BIGINT NOT NULL DEFAULT 0,
    content_hash TEXT NOT NULL DEFAULT '',
    indexed_at TIMESTAMPTZ,
    excluded_reason TEXT
);

CREATE INDEX IF NOT EXISTS idx_code_files_project_id ON code_files (project_id);
CREATE UNIQUE INDEX IF NOT EXISTS idx_code_files_project_path ON code_files (project_id, path);

CREATE TABLE IF NOT EXISTS symbols (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    file_id UUID NOT NULL REFERENCES code_files(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    start_line INT NOT NULL,
    end_line INT NOT NULL,
    signature TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_symbols_project_id ON symbols (project_id);
CREATE INDEX IF NOT EXISTS idx_symbols_file_id ON symbols (file_id);

CREATE TABLE IF NOT EXISTS relations (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    from_symbol_id UUID REFERENCES symbols(id) ON DELETE CASCADE,
    to_symbol_id UUID REFERENCES symbols(id) ON DELETE CASCADE,
    from_file_id UUID NOT NULL REFERENCES code_files(id) ON DELETE CASCADE,
    to_file_id UUID REFERENCES code_files(id) ON DELETE CASCADE,
    target_label TEXT NOT NULL DEFAULT '',
    kind TEXT NOT NULL,
    confidence REAL NOT NULL DEFAULT 0.5,
    evidence_file_id UUID NOT NULL REFERENCES code_files(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_relations_project_id ON relations (project_id);

CREATE TABLE IF NOT EXISTS code_chunks (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    file_id UUID NOT NULL REFERENCES code_files(id) ON DELETE CASCADE,
    start_line INT NOT NULL,
    end_line INT NOT NULL,
    index_ref TEXT NOT NULL,
    content_hash TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_code_chunks_project_id ON code_chunks (project_id);
CREATE INDEX IF NOT EXISTS idx_code_chunks_file_id ON code_chunks (file_id);

CREATE TABLE IF NOT EXISTS conversations (
    id UUID PRIMARY KEY,
    project_id UUID NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    owner_id TEXT NOT NULL,
    mode TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_conversations_project_id ON conversations (project_id);

CREATE TABLE IF NOT EXISTS messages (
    id UUID PRIMARY KEY,
    conversation_id UUID NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    body TEXT NOT NULL,
    structured_json JSONB,
    provider_ref TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_messages_conversation_id ON messages (conversation_id);

CREATE TABLE IF NOT EXISTS citations (
    id UUID PRIMARY KEY,
    message_id UUID NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    chunk_id UUID NOT NULL REFERENCES code_chunks(id) ON DELETE CASCADE,
    file_id UUID NOT NULL REFERENCES code_files(id) ON DELETE CASCADE,
    start_line INT NOT NULL,
    end_line INT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_citations_message_id ON citations (message_id);
