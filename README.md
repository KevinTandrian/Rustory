# Rustory — RepoMind AI (MVP)

**Rustory** adalah repositori pengembangan untuk **RepoMind AI**, platform intelijen codebase berbasis Rust yang membantu developer dan pembelajar memahami repositori perangkat lunak melalui indeks leksikal **Tantivy**, parsing struktural **Tree-sitter** (Rust & TypeScript/JavaScript), jawaban AI bersitasi terverifikasi, dan **Mode Belajar (Understand Mode)**.

> **Status Proyek:** Prototipe MVP untuk eksperimen lokal dan repositori uji kecil–menengah. Belum dirancang untuk menerima repositori privat di layanan online publik tanpa autentikasi dan *rate limiting* tambahan.

## Arsitektur & Teknologi
- **Backend API (`backend/api`)**: Rust + Axum + Tokio, isolasi per sesi lokal (`x-session-id`) & `project_id`, serta validasi sitasi.
- **Indexing Worker (`backend/worker`)**: Validasi & ekstraksi ZIP aman (anti *ZIP slip*, *symlink*, *ZIP bomb*), filter *secret* heuristik, parsing Tree-sitter, *chunking*, indexing Tantivy atomik per project, dan pembersihan retensi 24 jam.
- **Database (`migrations/`)**: PostgreSQL untuk metadata (`projects`, `index_jobs`, `code_files`, `symbols`, `relations`, `code_chunks`, `conversations`, `messages`, `citations`). Isi source code **tidak** diduplikasi ke PostgreSQL.
- **LLM Adapter (`backend/crates/llm`)**: `MockLlmProvider` (default untuk dev/tes tanpa biaya) dan `GeminiProvider` (membaca `GEMINI_API_KEY` dan `GEMINI_MODEL` via header `x-goog-api-key`).
- **Frontend (`apps/web`)**: Next.js + TypeScript + React Flow.

## Batas Keamanan & Cakupan (MVP)
- Maksimal ukuran ZIP: **25 MB**
- Maksimal entri dalam ZIP: **2.000 entri**
- Maksimal total ukuran hasil ekstrak: **100 MB**
- Maksimal ukuran per file teks: **1 MB**
- Tidak pernah mengeksekusi skrip, hook, atau build dari repositori yang diimpor.
- Parsing simbol/relasi Tree-sitter saat ini hanya mendukung **Rust** dan **TypeScript/JavaScript**; bahasa teks lain diindeks sebagai teks biasa.

## Prasyarat
- **Rust** (`rustup` + MSVC Build Tools di Windows)
- **Docker Desktop** (untuk PostgreSQL 16)
- **Node.js** 20+ & **npm**

## Menjalankan Secara Lokal

### 1. Siapkan Environment & PostgreSQL
Di Windows Command Prompt (`cmd`):
```cmd
copy .env.example .env
docker compose up -d
```
*(Di Linux/macOS gunakan `cp .env.example .env`.)*

Untuk mengaktifkan **Gemini API**, isi `.env`:
```env
LLM_PROVIDER=gemini
GEMINI_API_KEY=your_key_here
GEMINI_MODEL=gemini-3.5-flash-lite
```

### 2. Jalankan Backend API & Worker (2 Terminal Terpisah)
Terminal 1:
```cmd
cargo run --bin repomind-api
```
Terminal 2:
```cmd
cargo run --bin repomind-worker
```

### 3. Jalankan Frontend (Terminal 3)
```cmd
cd apps\web
npm install
npm run dev
```
Buka `http://localhost:3000`.

## Pengujian
```cmd
cargo test --workspace
```
- `repomind-ingestion`: menguji pencegahan *ZIP slip*, pemfilteran `.env` / `node_modules`, dan batas arsip.
- `repomind-indexer`: menguji ekstraksi simbol/impor Tree-sitter dan penulisan/pencarian Tantivy (termasuk query natural-language).
- `repomind-llm`: menguji `validate_citations`, pemisahan struktur data vs fungsi, mode `deeper`, serta pencegahan klaim tanpa bukti.

## Pelaporan Masalah & Kontribusi
- Jangan menyertakan file `.env`, API key, atau repositori privat di dalam laporan issue atau pull request.
- Laporkan bug atau kerentanan keamanan melalui tab **Issues** di repositori GitHub dengan menyertakan langkah reproduksi, versi OS, dan log error (yang sudah dibersihkan dari secret).

## Proses Rilis
1. Pastikan `cargo test --workspace`, `cd apps\web && npx tsc --noEmit`, dan `npm audit` telah dijalankan.
2. Pastikan `git status` bersih dari `.env`, folder `data/`, dan artefak build.
3. Buat tag versi (mis. `v0.1.0-mvp`) dengan catatan perubahan (*changelog*) dan batas MVP yang jelas.

## Lisensi
Proyek ini dirilis di bawah lisensi [MIT](LICENSE).
