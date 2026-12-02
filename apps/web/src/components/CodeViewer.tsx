"use client";

import React from "react";
import { CodeFile, SymbolItem } from "@/lib/api";

interface CodeViewerProps {
  file: CodeFile | null;
  content: string;
  startLine: number;
  endLine: number;
  totalLines: number;
  highlightRange?: { start: number; end: number } | null;
  symbols: SymbolItem[];
  loading: boolean;
  onJumpToLine: (line: number) => void;
}

export function CodeViewer({
  file,
  content,
  startLine,
  totalLines,
  highlightRange,
  symbols,
  loading,
  onJumpToLine,
}: CodeViewerProps) {
  if (!file) {
    return (
      <div
        className="card"
        style={{
          minHeight: 360,
          display: "flex",
          flexDirection: "column",
          justifyContent: "center",
          alignItems: "center",
          textAlign: "center",
          color: "var(--color-muted)",
          gap: "var(--space-xs)",
        }}
      >
        <div style={{ fontWeight: 600, color: "var(--color-ink)" }}>
          Pratinjau Kode Sumber
        </div>
        <div style={{ maxWidth: 320, fontSize: "var(--text-sm)" }}>
          Klik tombol Sumber pada jawaban AI, atau pilih file dari daftar untuk
          melihat baris kode aslinya di sini.
        </div>
      </div>
    );
  }

  const lines = content ? content.split("\n") : [];

  return (
    <div
      className="card"
      style={{ display: "flex", flexDirection: "column", gap: "var(--space-sm)" }}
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
        <div style={{ display: "flex", alignItems: "center", gap: "var(--space-xs)" }}>
          <strong style={{ fontFamily: "var(--font-outlier)", fontSize: "var(--text-sm)" }}>
            {file.path}
          </strong>
          <span className="badge">{file.language}</span>
        </div>
        <span style={{ color: "var(--color-muted)", fontSize: "var(--text-xs)" }}>
          {totalLines} baris
        </span>
      </div>

      {highlightRange && (
        <div className="highlight-notice">
          Menyorot baris <strong>{highlightRange.start}</strong> sampai{" "}
          <strong>{highlightRange.end}</strong> yang dirujuk oleh jawaban AI.
        </div>
      )}

      {symbols.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: "var(--space-2xs)" }}>
          <span style={{ fontSize: "var(--text-xs)", color: "var(--color-muted)" }}>
            Bagian penting dalam file ini (klik untuk melompat):
          </span>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "var(--space-2xs)" }}>
            {symbols.slice(0, 12).map((s) => (
              <button
                key={s.id}
                type="button"
                className="btn btn-sm"
                onClick={() => onJumpToLine(s.start_line)}
                title={`${s.kind}: ${s.signature}`}
              >
                <span style={{ color: "var(--color-muted)" }}>{s.kind}</span>
                <strong>{s.name}</strong>
                <span style={{ color: "var(--color-muted)" }}>L{s.start_line}</span>
              </button>
            ))}
          </div>
        </div>
      )}

      {loading ? (
        <div style={{ padding: "var(--space-md)", color: "var(--color-muted)" }}>
          Sedang membuka file…
        </div>
      ) : (
        <div className="code-scroll" style={{ maxHeight: 440 }}>
          <table style={{ width: "100%", borderCollapse: "collapse" }}>
            <tbody>
              {lines.map((lineText, idx) => {
                const lineNum = startLine + idx;
                const isHighlighted =
                  highlightRange &&
                  lineNum >= highlightRange.start &&
                  lineNum <= highlightRange.end;
                return (
                  <tr
                    key={lineNum}
                    className={isHighlighted ? "code-line-highlight" : undefined}
                  >
                    <td
                      className={`code-line-num ${
                        isHighlighted ? "code-line-num-highlight" : ""
                      }`}
                    >
                      {lineNum}
                    </td>
                    <td
                      style={{
                        padding: "var(--space-3xs) var(--space-sm)",
                        whiteSpace: "pre",
                      }}
                    >
                      {lineText || " "}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}
