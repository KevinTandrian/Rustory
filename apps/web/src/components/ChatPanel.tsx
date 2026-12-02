"use client";

import React, { useState } from "react";
import { ChatResponse, Citation, sendChat } from "@/lib/api";

interface ChatTurn {
  question: string;
  response: ChatResponse;
}

interface ChatPanelProps {
  projectId: string;
  llmProvider: string;
  disabled: boolean;
  onSelectCitation: (citation: Citation) => void;
}

const SAMPLE_QUESTIONS = [
  "Bagaimana alur utama program ini bekerja?",
  "Fungsi apa saja yang ditemukan di proyek ini?",
  "Apa yang terjadi saat ada input yang tidak valid?",
];

export function ChatPanel({
  projectId,
  llmProvider,
  disabled,
  onSelectCitation,
}: ChatPanelProps) {
  const [mode, setMode] = useState<"understand" | "answer">("understand");
  const [question, setQuestion] = useState("");
  const [consent, setConsent] = useState(false);
  const [conversationId, setConversationId] = useState<string | undefined>();
  const [turns, setTurns] = useState<ChatTurn[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [lastAttempt, setLastAttempt] = useState<{
    question: string;
    depth?: "simpler" | "deeper";
  } | null>(null);

  const isGemini = llmProvider.toLowerCase().startsWith("gemini");
  const providerLabel = isGemini
    ? `Gemini API (${llmProvider.replace("gemini:", "")})`
    : "Mode Lokal (Mock, tanpa kirim ke server luar)";

  async function ask(q: string, depth?: "simpler" | "deeper") {
    if (!q.trim() || !consent) return;
    setLoading(true);
    setError(null);
    setLastAttempt({ question: q.trim(), depth });
    try {
      const res = await sendChat(projectId, {
        question: q.trim(),
        mode,
        conversation_id: conversationId,
        depth,
        llm_consent: consent,
      });
      setConversationId(res.conversation_id);
      setTurns((prev) => [...prev, { question: q.trim(), response: res }]);
      if (!depth) setQuestion("");
    } catch (e) {
      setError(e instanceof Error ? e.message : "Gagal memproses pertanyaan");
    } finally {
      setLoading(false);
    }
  }

  return (
    <div
      className="card"
      style={{ display: "flex", flexDirection: "column", gap: "var(--space-md)" }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          flexWrap: "wrap",
          gap: "var(--space-xs)",
        }}
      >
        <div>
          <h3 style={{ margin: 0 }}>Asisten Belajar Kode</h3>
          <div style={{ fontSize: "var(--text-xs)", color: "var(--color-muted)" }}>
            {mode === "understand"
              ? "Belajar bertahap: menjelaskan alur, analogi, dan cek pemahaman."
              : "Jawaban ringkas: langsung ke inti jawaban beserta bukti baris kode."}
          </div>
        </div>
        <div className="groove-switcher" role="group" aria-label="Mode jawaban">
          <button
            type="button"
            className={`groove-btn ${
              mode === "understand" ? "groove-btn-active" : ""
            }`}
            onClick={() => setMode("understand")}
          >
            Belajar bertahap
          </button>
          <button
            type="button"
            className={`groove-btn ${
              mode === "answer" ? "groove-btn-active" : ""
            }`}
            onClick={() => setMode("answer")}
          >
            Jawaban ringkas
          </button>
        </div>
      </div>

      <label
        className={`consent-box ${consent ? "consent-box-active" : ""}`}
      >
        <input
          type="checkbox"
          checked={consent}
          onChange={(e) => setConsent(e.target.checked)}
          style={{ marginTop: 3 }}
        />
        <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-2xs)" }}>
          <span>
            <strong>Izinkan AI membaca potongan kode terpilih</strong> (dikirim
            ke <strong>{providerLabel}</strong>).
          </span>
          <span style={{ color: "var(--color-muted)" }}>
            File <code>.env</code>, kunci privat, folder build (<code>node_modules</code>,{" "}
            <code>target</code>), file biner, dan file lebih dari 1 MB otomatis
            dilewati. Biarkan kotak ini tidak dicentang jika Anda hanya ingin
            memakai fitur cari dan jelajah file tanpa AI.
          </span>
        </div>
      </label>

      {error && (
        <div
          className="lesson-surface banner-error"
          style={{
            flexDirection: "row",
            justifyContent: "space-between",
            alignItems: "center",
            flexWrap: "wrap",
          }}
        >
          <span style={{ fontSize: "var(--text-xs)" }}>{error}</span>
          {lastAttempt && (
            <button
              type="button"
              className="btn btn-sm"
              disabled={loading}
              onClick={() => ask(lastAttempt.question, lastAttempt.depth)}
            >
              Coba Lagi
            </button>
          )}
        </div>
      )}

      {turns.length === 0 && (
        <div className="lesson-surface">
          <div style={{ fontSize: "var(--text-xs)", color: "var(--color-muted)" }}>
            Bingung mulai dari mana? Coba klik salah satu pertanyaan ini:
          </div>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "var(--space-xs)" }}>
            {SAMPLE_QUESTIONS.map((sq) => (
              <button
                key={sq}
                type="button"
                className="btn btn-sm"
                style={{ textAlign: "left" }}
                disabled={disabled || loading}
                onClick={() => {
                  if (consent) {
                    ask(sq);
                  } else {
                    setQuestion(sq);
                  }
                }}
              >
                {sq}
              </button>
            ))}
          </div>
        </div>
      )}

      <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-sm)" }}>
        {turns.map((t, idx) => (
          <div key={t.response.message_id + idx} className="lesson-surface">
            <div style={{ fontWeight: 600, color: "var(--color-ink)" }}>
              Pertanyaan: {t.question}
            </div>

            {t.response.insufficient_evidence && (
              <span className="badge badge-warn" style={{ alignSelf: "flex-start" }}>
                Bukti di kode belum cukup untuk menjawab ini
              </span>
            )}

            {t.response.structured_lesson ? (
              <div
                style={{
                  display: "flex",
                  flexDirection: "column",
                  gap: "var(--space-xs)",
                }}
              >
                <div>
                  <strong>Gambaran Singkat:</strong>{" "}
                  {t.response.structured_lesson.overview}
                </div>
                <div>
                  <strong>Langkah Demi Langkah:</strong>
                  <ul style={{ margin: "4px 0 0 18px", padding: 0 }}>
                    {t.response.structured_lesson.steps.map((s, i) => (
                      <li key={i} style={{ marginBottom: 4 }}>
                        {s}
                      </li>
                    ))}
                  </ul>
                </div>
                {t.response.structured_lesson.analogy && (
                  <div style={{ color: "var(--color-ink-2)" }}>
                    <strong>Analogi Sederhana:</strong>{" "}
                    {t.response.structured_lesson.analogy}
                  </div>
                )}
                <div className="check-box">
                  <div>
                    <strong>Cek Pemahaman Anda:</strong>{" "}
                    {t.response.structured_lesson.check_question}
                  </div>
                  <div style={{ fontSize: "var(--text-xs)", color: "var(--color-muted)" }}>
                    Ketik jawaban Anda di kolom tanya di bawah untuk mendapat
                    umpan balik dari tutor.
                  </div>
                </div>
                <div>
                  <strong>Ringkasan:</strong>{" "}
                  {t.response.structured_lesson.summary}
                </div>
                <div
                  style={{
                    display: "flex",
                    gap: "var(--space-xs)",
                    marginTop: "var(--space-2xs)",
                    flexWrap: "wrap",
                  }}
                >
                  <button
                    type="button"
                    className="btn btn-sm"
                    disabled={loading}
                    onClick={() => ask(t.question, "simpler")}
                  >
                    Jelaskan Lebih Sederhana
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    disabled={loading}
                    onClick={() => ask(t.question, "deeper")}
                  >
                    Jelaskan Lebih Dalam
                  </button>
                </div>
              </div>
            ) : (
              <div style={{ whiteSpace: "pre-wrap" }}>{t.response.answer}</div>
            )}

            {t.response.citations.length > 0 && (
              <div
                style={{
                  display: "flex",
                  flexDirection: "column",
                  gap: "var(--space-2xs)",
                  paddingTop: "var(--space-xs)",
                  borderTop: "var(--rule-hair) solid var(--color-rule)",
                }}
              >
                <span style={{ fontSize: "var(--text-xs)", color: "var(--color-muted)" }}>
                  Buka bukti baris kode di panel kanan:
                </span>
                <div style={{ display: "flex", flexWrap: "wrap", gap: "var(--space-2xs)" }}>
                  {t.response.citations.map((c, cIdx) => (
                    <button
                      key={c.id}
                      type="button"
                      className="btn btn-citation"
                      onClick={() => onSelectCitation(c)}
                    >
                      Sumber {cIdx + 1}: {c.path} (baris {c.start_line}–
                      {c.end_line})
                    </button>
                  ))}
                </div>
              </div>
            )}

            <details style={{ fontSize: "var(--text-xs)", color: "var(--color-muted)" }}>
              <summary style={{ cursor: "pointer" }}>
                Info sumber AI ({t.response.provider})
              </summary>
              <div style={{ marginTop: 4 }}>{t.response.limitations}</div>
            </details>
          </div>
        ))}
      </div>

      <form
        onSubmit={(e) => {
          e.preventDefault();
          ask(question);
        }}
        style={{ display: "flex", gap: "var(--space-xs)" }}
      >
        <input
          className="input"
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
          placeholder={
            consent
              ? "Tanyakan tentang kode, atau jawab pertanyaan Cek Pemahaman di atas..."
              : "Centang kotak izin AI di atas untuk mulai bertanya..."
          }
          disabled={disabled || !consent || loading}
        />
        <button
          type="submit"
          className="btn btn-primary"
          disabled={disabled || !consent || loading || !question.trim()}
        >
          {loading ? "Menjawab..." : "Kirim"}
        </button>
      </form>
    </div>
  );
}
