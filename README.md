# Rustory

Rustory membantu kamu memahami proyek kode yang belum familiar. Unggah repositori, cari file atau fungsi, lalu ajukan pertanyaan tentang cara kerja kodenya. Jawaban AI menyertakan rujukan file dan baris agar kamu bisa memeriksanya sendiri.

**Mode Belajar** menjelaskan alur kode secara bertahap dan memberi pertanyaan untuk mengecek pemahaman.

> **Status:** Prototipe untuk penggunaan lokal dan repositori uji. Belum ditujukan untuk menerima repositori privat melalui layanan online publik.

## Fitur

- Unggah repositori dalam format ZIP dan lihat status indexing.
- Cari file, simbol, dan teks dalam kode.
- Tanyakan cara kerja kode dan buka baris sumber yang dirujuk.
- Pilih Mode Belajar atau Jawaban Ringkas.
- Lihat peta hubungan file yang berhasil diekstrak.
- Gunakan Mock Provider untuk pengembangan, atau Gemini API untuk jawaban AI.

## Batas saat ini

- Batas ZIP: 25 MB, maksimal 2.000 entri, dan maksimal 100 MB setelah diekstrak.
- File teks di atas 1 MB dilewati.
- Ekstraksi simbol dan relasi tersedia untuk Rust serta TypeScript/JavaScript. Bahasa lain tetap dapat dicari sebagai teks biasa.
- File repositori yang diunggah tidak dijalankan.
- File sumber disimpan sementara; kebijakan saat ini menetapkan retensi 24 jam.
- Jangan gunakan untuk repositori privat di deployment publik sebelum autentikasi dan pembatasan akses disiapkan.

## Teknologi

Rust, Axum, Tokio, Tree-sitter, Tantivy, PostgreSQL, Next.js, TypeScript, dan React Flow. Gemini digunakan melalui adapter provider; Qdrant tidak diperlukan untuk menjalankan MVP saat ini.

## Menjalankan secara lokal

### Prasyarat

- Rust dan toolchain yang sesuai dengan sistem operasi
- Docker Desktop
- Node.js 20 atau lebih baru dan npm
- Di Windows, MSVC Build Tools

### 1. Siapkan konfigurasi dan PostgreSQL

Di Command Prompt Windows:

```cmd
copy .env.example .env
docker compose up -d
```

Di Linux atau macOS:

```bash
cp .env.example .env
docker compose up -d
```

Untuk memakai Gemini, isi konfigurasi berikut di `.env`:

```env
LLM_PROVIDER=gemini
GEMINI_API_KEY=your_key_here
GEMINI_MODEL=gemini-3.5-flash-lite
```

Jangan commit file `.env` atau membagikan API key.

### 2. Jalankan backend dan worker

Jalankan masing-masing perintah di terminal terpisah:

```bash
cargo run --bin repomind-api
```

```bash
cargo run --bin repomind-worker
```

### 3. Jalankan frontend

```bash
cd apps/web
npm install
npm run dev
```

Buka [http://localhost:3000](http://localhost:3000).

## Pengujian

```bash
cargo test --workspace
```

Untuk pemeriksaan TypeScript:

```bash
cd apps/web
npx tsc --noEmit
```

## Privasi dan pelaporan masalah

Saat fitur AI digunakan, potongan kode yang relevan dapat dikirim ke Gemini API. File yang dikecualikan dan batas pemindaian ditampilkan di aplikasi. Jangan unggah kode rahasia sebelum memahami alur datanya.

Saat melaporkan masalah, hapus API key, file `.env`, data repositori privat, dan informasi sensitif dari log. Sertakan langkah untuk mengulang masalah dan pesan error yang sudah dibersihkan.

## Lisensi

Rustory dirilis di bawah lisensi [MIT](LICENSE).
