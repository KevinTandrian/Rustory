"use client";

import React, { useEffect, useState } from "react";
import {
  Citation,
  CodeFile,
  createDemoProject,
  deleteProject,
  getFileSnippet,
  getJobStatus,
  getProjectDetail,
  getProjectGraph,
  GraphEdgeData,
  GraphNodeData,
  IndexJob,
  listProjectFiles,
  listProjects,
  Project,
  SearchHit,
  searchProject,
  SymbolItem,
  uploadProjectZip,
} from "@/lib/api";
import { CodeViewer } from "@/components/CodeViewer";
import { ChatPanel } from "@/components/ChatPanel";
import { GraphPanel } from "@/components/GraphPanel";

type ActiveTab = "learn" | "explore" | "graph";

export default function HomePage() {
  const [projects, setProjects] = useState<Project[]>([]);
  const [activeProject, setActiveProject] = useState<Project | null>(null);
  const [activeJob, setActiveJob] = useState<IndexJob | null>(null);
  const [llmProvider, setLlmProvider] = useState<string>("mock");
  const [showStatusInfo, setShowStatusInfo] = useState(false);
  const [showUpload, setShowUpload] = useState(false);
  const [activeTab, setActiveTab] = useState<ActiveTab>("learn");
  const [confirmDelete, setConfirmDelete] = useState(false);

  const [files, setFiles] = useState<CodeFile[]>([]);
  const [selectedFile, setSelectedFile] = useState<CodeFile | null>(null);
  const [fileContent, setFileContent] = useState("");
  const [fileStartLine, setFileStartLine] = useState(1);
  const [fileEndLine, setFileEndLine] = useState(1);
  const [fileTotalLines, setFileTotalLines] = useState(0);
  const [fileSymbols, setFileSymbols] = useState<SymbolItem[]>([]);
  const [highlightRange, setHighlightRange] = useState<{
    start: number;
    end: number;
  } | null>(null);
  const [loadingFile, setLoadingFile] = useState(false);

  const [searchQuery, setSearchQuery] = useState("");
  const [searchHits, setSearchHits] = useState<SearchHit[]>([]);
  const [searching, setSearching] = useState(false);

  const [graphNodes, setGraphNodes] = useState<GraphNodeData[]>([]);
  const [graphEdges, setGraphEdges] = useState<GraphEdgeData[]>([]);
  const [graphNote, setGraphNote] = useState("");

  const [zipFile, setZipFile] = useState<File | null>(null);
  const [projectName, setProjectName] = useState("");
  const [uploading, setUploading] = useState(false);
  const [bannerError, setBannerError] = useState<string | null>(null);
  const [bannerInfo, setBannerInfo] = useState<string | null>(null);

  useEffect(() => {
    refreshProjects();
  }, []);

  async function refreshProjects() {
    try {
      const list = await listProjects();
      setProjects(list);
    } catch (e) {
      setBannerError(
        e instanceof Error ? e.message : "Gagal memuat daftar proyek"
      );
    }
  }

  async function selectProject(projectId: string) {
    setBannerError(null);
    setConfirmDelete(false);
    setShowUpload(false);
    setSelectedFile(null);
    setFileContent("");
    setSearchHits([]);
    setHighlightRange(null);
    setActiveTab("learn");
    try {
      const detail = await getProjectDetail(projectId);
      setActiveProject(detail.project);
      setActiveJob(detail.latest_job);
      if (detail.llm_provider) {
        setLlmProvider(detail.llm_provider);
      }
      if (
        detail.project.status === "ready" ||
        detail.project.status === "partial"
      ) {
        await loadProjectArtifacts(projectId);
      } else if (
        detail.latest_job &&
        (detail.latest_job.status === "queued" ||
          detail.latest_job.status === "processing")
      ) {
        pollJob(projectId, detail.latest_job.id);
      }
    } catch (e) {
      setBannerError(e instanceof Error ? e.message : "Gagal membuka proyek");
    }
  }

  async function loadProjectArtifacts(projectId: string) {
    const [fList, graph] = await Promise.all([
      listProjectFiles(projectId),
      getProjectGraph(projectId),
    ]);
    setFiles(fList);
    setGraphNodes(graph.nodes);
    setGraphEdges(graph.edges);
    setGraphNote(graph.note);
  }

  function pollJob(projectId: string, jobId: string) {
    const timer = setInterval(async () => {
      try {
        const job = await getJobStatus(projectId, jobId);
        setActiveJob(job);
        if (
          job.status === "completed" ||
          job.status === "partial" ||
          job.status === "failed"
        ) {
          clearInterval(timer);
          await refreshProjects();
          const detail = await getProjectDetail(projectId);
          setActiveProject(detail.project);
          if (job.status !== "failed") {
            await loadProjectArtifacts(projectId);
          }
        }
      } catch {
        clearInterval(timer);
      }
    }, 1000);
  }

  async function handleLoadDemo() {
    setUploading(true);
    setBannerError(null);
    setBannerInfo(null);
    try {
      const res = await createDemoProject();
      setShowUpload(false);
      await refreshProjects();
      await selectProject(res.project_id);
      pollJob(res.project_id, res.job_id);
    } catch (err) {
      setBannerError(
        err instanceof Error ? err.message : "Gagal memuat proyek demo"
      );
    } finally {
      setUploading(false);
    }
  }

  async function handleUpload(e: React.FormEvent) {
    e.preventDefault();
    if (!zipFile) return;
    setUploading(true);
    setBannerError(null);
    setBannerInfo(null);
    try {
      const res = await uploadProjectZip(zipFile, projectName);
      setZipFile(null);
      setProjectName("");
      setShowUpload(false);
      await refreshProjects();
      await selectProject(res.project_id);
      pollJob(res.project_id, res.job_id);
    } catch (err) {
      setBannerError(
        err instanceof Error ? err.message : "Gagal mengunggah file ZIP"
      );
    } finally {
      setUploading(false);
    }
  }

  async function openFile(
    fileId: string,
    startLine?: number,
    endLine?: number,
    highlight?: { start: number; end: number }
  ) {
    if (!activeProject) return;
    setLoadingFile(true);
    setBannerError(null);
    try {
      const windowStart = startLine ? Math.max(1, startLine - 15) : 1;
      const windowEnd = endLine ? endLine + 40 : windowStart + 240;
      const res = await getFileSnippet(
        activeProject.id,
        fileId,
        windowStart,
        windowEnd
      );
      setSelectedFile(res.file);
      setFileContent(res.content);
      setFileStartLine(res.start_line);
      setFileEndLine(res.end_line);
      setFileTotalLines(res.total_lines);
      setFileSymbols(res.symbols);
      setHighlightRange(highlight ?? null);
    } catch (e) {
      setBannerError(
        e instanceof Error ? e.message : "Gagal membuka cuplikan file"
      );
    } finally {
      setLoadingFile(false);
    }
  }

  async function handleSearch(e: React.FormEvent) {
    e.preventDefault();
    if (!activeProject || !searchQuery.trim()) return;
    setSearching(true);
    setBannerError(null);
    setActiveTab("explore");
    try {
      const hits = await searchProject(activeProject.id, searchQuery.trim());
      setSearchHits(hits);
    } catch (e) {
      setBannerError(e instanceof Error ? e.message : "Pencarian gagal");
    } finally {
      setSearching(false);
    }
  }

  async function handleDeleteActive() {
    if (!activeProject) return;
    setBannerError(null);
    try {
      const res = await deleteProject(activeProject.id);
      setBannerInfo(
        res.deleted
          ? "Proyek beserta seluruh file sementaranya berhasil dihapus."
          : "Penghapusan selesai sebagian; periksa status penyimpanan."
      );
      setActiveProject(null);
      setActiveJob(null);
      setConfirmDelete(false);
      setFiles([]);
      setSelectedFile(null);
      setGraphNodes([]);
      setGraphEdges([]);
      await refreshProjects();
    } catch (e) {
      setBannerError(
        e instanceof Error ? e.message : "Gagal menghapus proyek"
      );
    }
  }

  const indexedFiles = files.filter((f) => !f.excluded_reason);
  const skippedFiles = files.filter((f) => !!f.excluded_reason);
  const isReady =
    activeProject?.status === "ready" || activeProject?.status === "partial";
  const isOnboarding = !activeProject || showUpload;

  function friendlyStatus(status: string) {
    if (status === "ready") return "Siap Dipelajari";
    if (status === "partial") return "Siap (Sebagian File Dilewati)";
    if (status === "failed") return "Gagal Diproses";
    return "Sedang Disiapkan...";
  }

  return (
    <div className="app-shell">
      {/* Left Sidebar */}
      <aside className="app-sidebar">
        <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-lg)" }}>
          <div className="brand-row">
            <div className="brand-mark">R</div>
            <div>
              <div className="brand-title">Rustory</div>
              <div className="brand-sub">Asisten Belajar Kode</div>
            </div>
          </div>

          <nav className="nav-group" aria-label="Navigasi utama">
            <div className="nav-heading">Menu</div>
            <button
              type="button"
              className={`sidebar-nav-item ${
                isOnboarding ? "sidebar-nav-item-active" : ""
              }`}
              onClick={() => setShowUpload(true)}
            >
              <span>+ Unggah Proyek</span>
            </button>
            <button
              type="button"
              className={`sidebar-nav-item ${
                !isOnboarding && activeTab === "learn"
                  ? "sidebar-nav-item-active"
                  : ""
              }`}
              disabled={!activeProject || !isReady}
              onClick={() => {
                setShowUpload(false);
                setActiveTab("learn");
              }}
            >
              <span>1. Tanya dan Belajar</span>
            </button>
            <button
              type="button"
              className={`sidebar-nav-item ${
                !isOnboarding && activeTab === "explore"
                  ? "sidebar-nav-item-active"
                  : ""
              }`}
              disabled={!activeProject || !isReady}
              onClick={() => {
                setShowUpload(false);
                setActiveTab("explore");
              }}
            >
              <span>2. Cari dan Jelajahi</span>
              {isReady && <span className="badge">{indexedFiles.length}</span>}
            </button>
            <button
              type="button"
              className={`sidebar-nav-item ${
                !isOnboarding && activeTab === "graph"
                  ? "sidebar-nav-item-active"
                  : ""
              }`}
              disabled={!activeProject || !isReady}
              onClick={() => {
                setShowUpload(false);
                setActiveTab("graph");
              }}
            >
              <span>3. Peta Hubungan</span>
            </button>
          </nav>

          <div className="nav-group">
            <div className="nav-heading">Proyek sesi ini</div>
            {projects.length === 0 ? (
              <div
                style={{
                  fontSize: "var(--text-xs)",
                  color: "var(--color-muted)",
                  padding: "var(--space-2xs) var(--space-sm)",
                }}
              >
                Belum ada proyek.
              </div>
            ) : (
              projects.map((p) => (
                <button
                  key={p.id}
                  type="button"
                  className={`sidebar-nav-item ${
                    activeProject?.id === p.id && !showUpload
                      ? "sidebar-nav-item-active"
                      : ""
                  }`}
                  onClick={() => selectProject(p.id)}
                  title={p.name}
                >
                  <span
                    style={{
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {p.name}
                  </span>
                </button>
              ))
            )}
          </div>
        </div>

        <div className="privacy-board">
          <div className="privacy-board-title">Keamanan dan Privasi</div>
          <div className="privacy-board-copy">
            Kode tidak pernah dijalankan. File rahasia dilewati dan data
            otomatis dihapus dalam 24 jam.
          </div>
        </div>
      </aside>

      {/* Main Content Area */}
      <div className="app-main-col">
        <header className="app-topbar">
          <form
            onSubmit={handleSearch}
            style={{ flex: 1, maxWidth: 420, display: "flex", gap: "var(--space-xs)" }}
          >
            <input
              className="input"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder={
                isReady
                  ? "Cari nama file, fungsi, atau kata kunci kode..."
                  : "Pilih atau unggah proyek untuk mulai mencari..."
              }
              disabled={!isReady}
            />
            {isReady && searchQuery.trim() && (
              <button
                type="submit"
                className="btn btn-primary"
                disabled={searching}
              >
                {searching ? "..." : "Cari"}
              </button>
            )}
          </form>

          <div style={{ display: "flex", alignItems: "center", gap: "var(--space-xs)" }}>
            <span className="badge badge-ok">Sesi Lokal Terlindungi</span>
          </div>
        </header>

        <main className="app-content">
          {bannerError && (
            <div
              className="card banner-error"
              style={{ marginBottom: "var(--space-md)" }}
            >
              {bannerError}
            </div>
          )}

          {bannerInfo && (
            <div
              className="card banner-info"
              style={{ marginBottom: "var(--space-md)" }}
            >
              {bannerInfo}
            </div>
          )}

          {/* Onboarding / Upload View */}
          {isOnboarding && (
            <div style={{ maxWidth: 720, margin: "var(--space-sm) auto" }}>
              <div style={{ marginBottom: "var(--space-md)" }}>
                <h1>Dashboard Proyek</h1>
                <p
                  className="lead"
                  style={{ color: "var(--color-muted)", marginTop: "var(--space-2xs)" }}
                >
                  Unggah folder proyek (.zip) atau coba proyek demo untuk mulai
                  memahami alur kodenya bersama Rustory.
                </p>
              </div>

              <form
                onSubmit={handleUpload}
                className="card"
                style={{
                  display: "flex",
                  flexDirection: "column",
                  gap: "var(--space-md)",
                  padding: "var(--space-lg)",
                }}
              >
                <div className="step-strip">
                  <div className="step-item">
                    <strong>1. Unggah ZIP</strong>
                    <div style={{ color: "var(--color-muted)" }}>
                      Pilih arsip proyek atau klik Proyek Demo.
                    </div>
                  </div>
                  <div className="step-item">
                    <strong>2. Tanya AI</strong>
                    <div style={{ color: "var(--color-muted)" }}>
                      Belajar bertahap atau jawaban ringkas.
                    </div>
                  </div>
                  <div className="step-item">
                    <strong>3. Cek Bukti Kode</strong>
                    <div style={{ color: "var(--color-muted)" }}>
                      Klik sumber untuk lihat baris aslinya.
                    </div>
                  </div>
                </div>

                <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-2xs)" }}>
                  <label
                    htmlFor="project-name-input"
                    style={{ fontSize: "var(--text-sm)", fontWeight: 500 }}
                  >
                    Nama Proyek (opsional)
                  </label>
                  <input
                    id="project-name-input"
                    className="input"
                    type="text"
                    placeholder="Contoh: Aplikasi Toko Online Saya"
                    value={projectName}
                    onChange={(e) => setProjectName(e.target.value)}
                  />
                </div>

                <div className="dropzone">
                  <label
                    htmlFor="zip-file-input"
                    style={{ fontSize: "var(--text-sm)", fontWeight: 600 }}
                  >
                    Pilih File .ZIP Proyek
                  </label>
                  <input
                    id="zip-file-input"
                    type="file"
                    accept=".zip,application/zip"
                    onChange={(e) => setZipFile(e.target.files?.[0] ?? null)}
                  />
                  {zipFile && (
                    <div style={{ fontSize: "var(--text-xs)", color: "var(--color-paid)" }}>
                      Siap diunggah: <strong>{zipFile.name}</strong> (
                      {(zipFile.size / 1024).toFixed(1)} KB)
                    </div>
                  )}
                </div>

                <div style={{ display: "flex", gap: "var(--space-sm)", flexWrap: "wrap" }}>
                  <button
                    type="submit"
                    className="btn btn-primary"
                    style={{ flex: 1 }}
                    disabled={!zipFile || uploading}
                  >
                    {uploading ? "Sedang Mengunggah..." : "Unggah dan Mulai Pelajari"}
                  </button>
                  <button
                    type="button"
                    className="btn"
                    disabled={uploading}
                    onClick={handleLoadDemo}
                  >
                    Coba dengan Proyek Demo
                  </button>
                </div>

                <details style={{ fontSize: "var(--text-xs)", color: "var(--color-muted)" }}>
                  <summary style={{ cursor: "pointer" }}>
                    Info keamanan, privasi dan batas ukuran file
                  </summary>
                  <ul style={{ margin: "8px 0 0", paddingLeft: 18 }}>
                    <li>Kode Anda tidak pernah dijalankan atau dieksekusi.</li>
                    <li>
                      File rahasia (seperti <code>.env</code> atau kunci privat)
                      dan folder besar (<code>node_modules</code>,{" "}
                      <code>target</code>) otomatis dilewati secara heuristik.
                    </li>
                    <li>
                      Batas ukuran: ZIP maks 25 MB, maks 2.000 file, total
                      ekstrak maks 100 MB, per file teks maks 1 MB.
                    </li>
                    <li>
                      Data proyek otomatis kedaluwarsa dalam 24 jam atau bisa
                      Anda hapus kapan saja.
                    </li>
                  </ul>
                </details>
              </form>
            </div>
          )}

          {/* Active Project Workspace */}
          {activeProject && !showUpload && (
            <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-md)" }}>
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "flex-start",
                  flexWrap: "wrap",
                  gap: "var(--space-sm)",
                }}
              >
                <div>
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: "var(--space-sm)",
                      flexWrap: "wrap",
                    }}
                  >
                    <h1>{activeProject.name}</h1>
                    <button
                      type="button"
                      onClick={() => setShowStatusInfo((v) => !v)}
                      title="Klik untuk melihat arti status ini"
                      className={`badge ${
                        activeProject.status === "ready"
                          ? "badge-ok"
                          : activeProject.status === "failed"
                          ? "badge-err"
                          : "badge-warn"
                      }`}
                      style={{ cursor: "pointer" }}
                    >
                      {friendlyStatus(activeProject.status)} (info)
                    </button>
                  </div>
                  <p
                    style={{
                      marginTop: "var(--space-2xs)",
                      color: "var(--color-muted)",
                      fontSize: "var(--text-sm)",
                    }}
                  >
                    {activeTab === "learn"
                      ? "Langkah 1 dari 3: Mulai dengan bertanya di bawah, lalu klik Sumber pada jawaban untuk membuka kodenya."
                      : activeTab === "explore"
                      ? "Langkah 2 dari 3: Cari kata kunci atau pilih file di daftar untuk membaca kodenya."
                      : "Langkah 3 dari 3: Lihat peta hubungan antar file, atau klik kotak file untuk membuka isinya."}
                  </p>
                  {showStatusInfo && (
                    <div
                      className="card"
                      style={{
                        fontSize: "var(--text-xs)",
                        color: "var(--color-muted)",
                        marginTop: "var(--space-xs)",
                        padding: "var(--space-xs) var(--space-sm)",
                      }}
                    >
                      {activeProject.status === "ready"
                        ? "Semua file teks yang diizinkan sudah selesai dibaca dan siap ditanyakan ke AI atau dicari."
                        : activeProject.status === "partial"
                        ? "Proyek siap dipelajari. Beberapa file (seperti .env, file biner, atau folder build) otomatis dilewati demi keamanan."
                        : activeProject.status === "failed"
                        ? "Proses membaca arsip gagal. Periksa pesan error di bawah."
                        : "Sistem sedang memeriksa keamanan file dan menyiapkan indeks pencarian."}
                    </div>
                  )}
                  {activeJob?.error_message && (
                    <div
                      style={{
                        fontSize: "var(--text-xs)",
                        color: "var(--color-error)",
                        marginTop: "var(--space-2xs)",
                      }}
                    >
                      {activeJob.error_message}
                    </div>
                  )}
                </div>

                <div>
                  {!confirmDelete ? (
                    <button
                      type="button"
                      className="btn btn-danger"
                      onClick={() => setConfirmDelete(true)}
                    >
                      Hapus Proyek
                    </button>
                  ) : (
                    <div style={{ display: "flex", gap: "var(--space-xs)", alignItems: "center" }}>
                      <span style={{ fontSize: "var(--text-xs)", color: "var(--color-error)" }}>
                        Yakin hapus permanen?
                      </span>
                      <button
                        type="button"
                        className="btn btn-danger btn-sm"
                        onClick={handleDeleteActive}
                      >
                        Ya, Hapus
                      </button>
                      <button
                        type="button"
                        className="btn btn-sm"
                        onClick={() => setConfirmDelete(false)}
                      >
                        Batal
                      </button>
                    </div>
                  )}
                </div>
              </div>

              {/* Indexing Progress State */}
              {!isReady && activeProject.status !== "failed" && (
                <div
                  className="card"
                  style={{ padding: "var(--space-lg)", textAlign: "center" }}
                >
                  <h3 style={{ marginBottom: "var(--space-xs)" }}>
                    Sedang Menyiapkan Proyek Anda…
                  </h3>
                  <p style={{ color: "var(--color-muted)", marginBottom: "var(--space-xs)" }}>
                    Tahap saat ini:{" "}
                    <strong>
                      {activeJob?.stage === "extracting"
                        ? "1/3 Memeriksa keamanan arsip ZIP"
                        : activeJob?.stage === "scanning" ||
                          activeJob?.stage === "parsing"
                        ? "2/3 Membaca struktur dan simbol kode"
                        : "3/3 Menyusun indeks pencarian"}
                    </strong>
                  </p>
                  <div style={{ fontSize: "var(--text-xs)", color: "var(--color-muted)" }}>
                    Biasanya selesai dalam beberapa detik.
                  </div>
                </div>
              )}

              {/* 4 KPI Summary Cards */}
              {isReady && (
                <div className="kpi-grid">
                  <div className="card kpi-hero">
                    <div className="kpi-label">File Terindeks</div>
                    <div className="kpi-value">{indexedFiles.length}</div>
                    <div className="kpi-label">Siap ditanyakan dan dicari</div>
                  </div>
                  <div className="card">
                    <div className="kpi-label">Simbol Diekstrak</div>
                    <div className="kpi-value">
                      {activeJob?.stats_json?.symbols_extracted ?? 0}
                    </div>
                    <div className="kpi-label">Fungsi dan struktur data</div>
                  </div>
                  <div className="card">
                    <div className="kpi-label">Relasi Terdeteksi</div>
                    <div className="kpi-value">
                      {activeJob?.stats_json?.relations_extracted ?? 0}
                    </div>
                    <div className="kpi-label">Impor antar modul</div>
                  </div>
                  <div className="card">
                    <div className="kpi-label">File Dilewati</div>
                    <div className="kpi-value">{skippedFiles.length}</div>
                    <div className="kpi-label">Filter keamanan/ukuran</div>
                  </div>
                </div>
              )}

              {/* TAB 1: Learn */}
              {isReady && activeTab === "learn" && (
                <div
                  className={selectedFile ? "split-grid" : undefined}
                  style={!selectedFile ? { display: "grid", gridTemplateColumns: "minmax(0, 1fr)" } : undefined}
                >
                  <ChatPanel
                    projectId={activeProject.id}
                    llmProvider={llmProvider}
                    disabled={!isReady}
                    onSelectCitation={(c: Citation) =>
                      openFile(c.file_id, c.start_line, c.end_line, {
                        start: c.start_line,
                        end: c.end_line,
                      })
                    }
                  />

                  {selectedFile && (
                    <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-xs)" }}>
                      <div style={{ display: "flex", justifyContent: "flex-end" }}>
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() => {
                            setSelectedFile(null);
                            setHighlightRange(null);
                          }}
                        >
                          Tutup Pratinjau Kode
                        </button>
                      </div>
                      <CodeViewer
                        file={selectedFile}
                        content={fileContent}
                        startLine={fileStartLine}
                        endLine={fileEndLine}
                        totalLines={fileTotalLines}
                        highlightRange={highlightRange}
                        symbols={fileSymbols}
                        loading={loadingFile}
                        onJumpToLine={(line) => {
                          if (selectedFile) {
                            openFile(selectedFile.id, line, line + 40, {
                              start: line,
                              end: line,
                            });
                          }
                        }}
                      />
                    </div>
                  )}
                </div>
              )}

              {/* TAB 2: Explore & Search */}
              {isReady && activeTab === "explore" && (
                <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-md)" }}>
                  {searchHits.length > 0 && (
                    <div
                      className="card"
                      style={{ display: "flex", flexDirection: "column", gap: "var(--space-xs)" }}
                    >
                      <div style={{ fontWeight: 600, fontSize: "var(--text-sm)" }}>
                        Hasil Pencarian ({searchHits.length})
                      </div>
                      <div
                        style={{
                          display: "flex",
                          flexDirection: "column",
                          gap: "var(--space-2xs)",
                          maxHeight: 220,
                          overflowY: "auto",
                        }}
                      >
                        {searchHits.map((h) => (
                          <button
                            key={h.chunk_id}
                            type="button"
                            className="btn"
                            style={{
                              minHeight: "auto",
                              flexDirection: "column",
                              alignItems: "flex-start",
                              textAlign: "left",
                              padding: "var(--space-xs) var(--space-sm)",
                            }}
                            onClick={() =>
                              openFile(h.file_id, h.start_line, h.end_line, {
                                start: h.start_line,
                                end: h.end_line,
                              })
                            }
                          >
                            <div
                              style={{
                                fontFamily: "var(--font-outlier)",
                                fontSize: "var(--text-xs)",
                                color: "var(--color-paid)",
                                fontWeight: 600,
                              }}
                            >
                              {h.path} (baris {h.start_line}–{h.end_line})
                            </div>
                            <div
                              style={{
                                fontFamily: "var(--font-outlier)",
                                fontSize: "var(--text-xs)",
                                color: "var(--color-muted)",
                                whiteSpace: "pre-wrap",
                              }}
                            >
                              {h.snippet.slice(0, 160)}
                            </div>
                          </button>
                        ))}
                      </div>
                    </div>
                  )}

                  <div className="split-explore">
                    <div
                      className="card"
                      style={{ display: "flex", flexDirection: "column", gap: "var(--space-xs)" }}
                    >
                      <strong style={{ fontSize: "var(--text-sm)" }}>Daftar File</strong>
                      <div
                        style={{
                          maxHeight: 400,
                          overflowY: "auto",
                          display: "flex",
                          flexDirection: "column",
                          gap: "var(--space-2xs)",
                        }}
                      >
                        {indexedFiles.map((f) => (
                          <button
                            key={f.id}
                            type="button"
                            className={`sidebar-nav-item ${
                              selectedFile?.id === f.id
                                ? "sidebar-nav-item-active"
                                : ""
                            }`}
                            style={{
                              minHeight: 34,
                              padding: "var(--space-2xs) var(--space-xs)",
                              fontSize: "var(--text-xs)",
                              fontFamily: "var(--font-outlier)",
                            }}
                            onClick={() => openFile(f.id)}
                          >
                            <span
                              style={{
                                overflow: "hidden",
                                textOverflow: "ellipsis",
                                whiteSpace: "nowrap",
                              }}
                            >
                              {f.path}
                            </span>
                          </button>
                        ))}
                      </div>

                      {skippedFiles.length > 0 && (
                        <details
                          style={{
                            fontSize: "var(--text-xs)",
                            color: "var(--color-muted)",
                            marginTop: "var(--space-2xs)",
                          }}
                        >
                          <summary style={{ cursor: "pointer" }}>
                            {skippedFiles.length} file dilewati otomatis
                          </summary>
                          <ul style={{ paddingLeft: 16, marginTop: 6 }}>
                            {skippedFiles.slice(0, 25).map((sf) => (
                              <li key={sf.id}>
                                <code>{sf.path}</code> ({sf.excluded_reason})
                              </li>
                            ))}
                          </ul>
                        </details>
                      )}
                    </div>

                    <CodeViewer
                      file={selectedFile}
                      content={fileContent}
                      startLine={fileStartLine}
                      endLine={fileEndLine}
                      totalLines={fileTotalLines}
                      highlightRange={highlightRange}
                      symbols={fileSymbols}
                      loading={loadingFile}
                      onJumpToLine={(line) => {
                        if (selectedFile) {
                          openFile(selectedFile.id, line, line + 40, {
                            start: line,
                            end: line,
                          });
                        }
                      }}
                    />
                  </div>
                </div>
              )}

              {/* TAB 3: Relation Graph */}
              {isReady && activeTab === "graph" && (
                <GraphPanel
                  nodes={graphNodes}
                  edges={graphEdges}
                  note={graphNote}
                  onSelectFile={(fid) => {
                    openFile(fid);
                    setActiveTab("explore");
                  }}
                />
              )}
            </div>
          )}
        </main>
      </div>
    </div>
  );
}
