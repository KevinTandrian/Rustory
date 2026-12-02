export interface Project {
  id: string;
  owner_id: string;
  name: string;
  source_type: string;
  status: string;
  limitations_note?: string | null;
  created_at: string;
  expires_at: string;
}

export interface IndexStats {
  total_entries?: number;
  files_indexed?: number;
  files_skipped?: number;
  symbols_extracted?: number;
  relations_extracted?: number;
  chunks_created?: number;
  skipped_by_reason?: Record<string, number>;
  languages_detected?: Record<string, number>;
}

export interface IndexJob {
  id: string;
  project_id: string;
  status: string;
  stage: string;
  error_code?: string | null;
  error_message?: string | null;
  stats_json: IndexStats;
}

export interface CodeFile {
  id: string;
  project_id: string;
  path: string;
  language: string;
  size_bytes: number;
  excluded_reason?: string | null;
}

export interface SymbolItem {
  id: string;
  name: string;
  kind: string;
  start_line: number;
  end_line: number;
  signature: string;
}

export interface SearchHit {
  chunk_id: string;
  file_id: string;
  path: string;
  language: string;
  start_line: number;
  end_line: number;
  snippet: string;
  score: number;
}

export interface Citation {
  id: string;
  message_id: string;
  chunk_id: string;
  file_id: string;
  path: string;
  start_line: number;
  end_line: number;
}

export interface UnderstandLesson {
  overview: string;
  steps: string[];
  analogy?: string | null;
  check_question: string;
  summary: string;
}

export interface ChatResponse {
  conversation_id: string;
  message_id: string;
  mode: "answer" | "understand";
  answer: string;
  structured_lesson?: UnderstandLesson | null;
  citations: Citation[];
  limitations: string;
  insufficient_evidence: boolean;
  provider: string;
}

export interface GraphNodeData {
  id: string;
  label: string;
  language: string;
  file_id: string;
}

export interface GraphEdgeData {
  id: string;
  source: string;
  target: string;
  kind: string;
  confidence: number;
  target_label: string;
}

const API_BASE =
  process.env.NEXT_PUBLIC_API_BASE_URL ?? "http://localhost:8080";

const SESSION_KEY = "repomind_session_token";

async function issueNewSessionToken(): Promise<string> {
  const res = await fetch(`${API_BASE}/api/session`, { method: "POST" });
  const data = await res.json().catch(() => ({}));
  if (!res.ok || !data?.session_token) {
    throw new Error("Gagal membuat token sesi lokal");
  }
  if (typeof window !== "undefined") {
    window.localStorage.setItem(SESSION_KEY, data.session_token);
  }
  return data.session_token as string;
}

export async function getOrCreateSessionToken(): Promise<string> {
  if (typeof window === "undefined") return "";
  const existing = window.localStorage.getItem(SESSION_KEY);
  if (existing && existing.includes(".")) {
    return existing;
  }
  return issueNewSessionToken();
}

async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  let token = await getOrCreateSessionToken();
  const buildHeaders = (t: string) => {
    const h = new Headers(init?.headers);
    h.set("x-session-id", t);
    return h;
  };

  let res = await fetch(`${API_BASE}${path}`, {
    ...init,
    headers: buildHeaders(token),
  });

  if (res.status === 401) {
    token = await issueNewSessionToken();
    res = await fetch(`${API_BASE}${path}`, {
      ...init,
      headers: buildHeaders(token),
    });
  }

  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    const msg = data?.error?.message || `HTTP ${res.status}`;
    throw new Error(msg);
  }
  return data as T;
}

export async function createDemoProject(): Promise<{
  project_id: string;
  job_id: string;
  status: string;
}> {
  return apiFetch("/api/projects/demo", { method: "POST" });
}

export async function listProjects(): Promise<Project[]> {
  const res = await apiFetch<{ projects: Project[] }>("/api/projects");
  return res.projects;
}

export async function uploadProjectZip(
  file: File,
  name?: string
): Promise<{ project_id: string; job_id: string; status: string }> {
  const form = new FormData();
  form.append("file", file);
  if (name && name.trim()) {
    form.append("name", name.trim());
  }
  return apiFetch("/api/projects", {
    method: "POST",
    body: form,
  });
}

export async function getProjectDetail(id: string): Promise<{
  project: Project;
  latest_job: IndexJob | null;
  llm_provider?: string;
}> {
  return apiFetch(`/api/projects/${id}`);
}

export async function getJobStatus(
  projectId: string,
  jobId: string
): Promise<IndexJob> {
  const res = await apiFetch<{ job: IndexJob }>(
    `/api/projects/${projectId}/jobs/${jobId}`
  );
  return res.job;
}

export async function listProjectFiles(projectId: string): Promise<CodeFile[]> {
  const res = await apiFetch<{ files: CodeFile[] }>(
    `/api/projects/${projectId}/files`
  );
  return res.files;
}

export async function getFileSnippet(
  projectId: string,
  fileId: string,
  startLine?: number,
  endLine?: number
): Promise<{
  file: CodeFile;
  start_line: number;
  end_line: number;
  total_lines: number;
  content: string;
  symbols: SymbolItem[];
}> {
  const params = new URLSearchParams();
  if (startLine) params.set("start_line", String(startLine));
  if (endLine) params.set("end_line", String(endLine));
  const qs = params.toString() ? `?${params.toString()}` : "";
  return apiFetch(`/api/projects/${projectId}/files/${fileId}${qs}`);
}

export async function searchProject(
  projectId: string,
  q: string
): Promise<SearchHit[]> {
  const res = await apiFetch<{ hits: SearchHit[] }>(
    `/api/projects/${projectId}/search?q=${encodeURIComponent(q)}`
  );
  return res.hits;
}

export async function sendChat(
  projectId: string,
  payload: {
    question: string;
    mode: "answer" | "understand";
    conversation_id?: string;
    depth?: "simpler" | "deeper";
    llm_consent: boolean;
  }
): Promise<ChatResponse> {
  return apiFetch(`/api/projects/${projectId}/chat`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(payload),
  });
}

export async function getProjectGraph(projectId: string): Promise<{
  nodes: GraphNodeData[];
  edges: GraphEdgeData[];
  note: string;
}> {
  return apiFetch(`/api/projects/${projectId}/graph`);
}

export async function deleteProject(
  projectId: string
): Promise<{ deleted: boolean }> {
  return apiFetch(`/api/projects/${projectId}`, { method: "DELETE" });
}
