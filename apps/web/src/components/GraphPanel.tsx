"use client";

import React, { useMemo, useState } from "react";
import {
  Background,
  Controls,
  Edge,
  Node,
  ReactFlow,
} from "@xyflow/react";
import { GraphEdgeData, GraphNodeData } from "@/lib/api";

interface GraphPanelProps {
  nodes: GraphNodeData[];
  edges: GraphEdgeData[];
  note: string;
  onSelectFile: (fileId: string) => void;
}

export function GraphPanel({
  nodes,
  edges,
  note,
  onSelectFile,
}: GraphPanelProps) {
  const [viewMode, setViewMode] = useState<"graph" | "list">("graph");

  const rfNodes: Node[] = useMemo(
    () =>
      nodes.map((n, i) => ({
        id: n.id,
        position: {
          x: (i % 4) * 230,
          y: Math.floor(i / 4) * 95,
        },
        data: {
          label: n.label,
          fileId: n.file_id,
        },
        style: {
          background: n.id.startsWith("file:")
            ? "var(--color-cotton)"
            : "var(--color-paper-2)",
          color: "var(--color-ink)",
          border: n.id.startsWith("file:")
            ? "1.5px solid var(--color-paid)"
            : "1px dashed var(--color-muted)",
          borderRadius: 8,
          fontSize: 12,
          fontWeight: n.id.startsWith("file:") ? 600 : 400,
          padding: 8,
          width: 200,
        },
      })),
    [nodes]
  );

  const rfEdges: Edge[] = useMemo(
    () =>
      edges.map((e) => ({
        id: e.id,
        source: e.source,
        target: e.target,
        label: e.kind,
        style: { stroke: "var(--color-muted)" },
        labelStyle: { fill: "var(--color-ink-2)", fontSize: 11 },
      })),
    [edges]
  );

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
        <div>
          <h3 style={{ margin: 0 }}>Peta Hubungan Antar File</h3>
          <div style={{ fontSize: "var(--text-xs)", color: "var(--color-muted)" }}>
            Menunjukkan file mana yang mengimpor atau terhubung dengan bagian
            lain. Klik kotak file untuk melihat isinya.
          </div>
        </div>
        <div className="groove-switcher" role="group" aria-label="Tampilan peta">
          <button
            type="button"
            className={`groove-btn ${
              viewMode === "graph" ? "groove-btn-active" : ""
            }`}
            onClick={() => setViewMode("graph")}
          >
            Tampilan Peta
          </button>
          <button
            type="button"
            className={`groove-btn ${
              viewMode === "list" ? "groove-btn-active" : ""
            }`}
            onClick={() => setViewMode("list")}
          >
            Tampilan Daftar
          </button>
        </div>
      </div>

      {nodes.length === 0 ? (
        <div
          style={{
            color: "var(--color-muted)",
            fontSize: "var(--text-sm)",
            padding: "var(--space-sm)",
          }}
        >
          Belum ada hubungan antar file yang terdeteksi pada proyek ini.
        </div>
      ) : viewMode === "graph" ? (
        <div className="graph-canvas">
          <ReactFlow
            nodes={rfNodes}
            edges={rfEdges}
            fitView
            onNodeClick={(_, node) => {
              const fid = node.data?.fileId as string | undefined;
              if (fid) onSelectFile(fid);
            }}
          >
            <Background color="var(--color-rule)" gap={18} />
            <Controls />
          </ReactFlow>
        </div>
      ) : (
        <ul style={{ margin: 0, paddingLeft: 18, maxHeight: 340, overflowY: "auto" }}>
          {edges.map((e) => (
            <li
              key={e.id}
              style={{ marginBottom: 6, fontSize: "var(--text-xs)" }}
            >
              <code>{e.source}</code>{" "}
              <strong>({e.kind})</strong>{" "}
              <code>{e.target_label}</code>{" "}
              <span style={{ color: "var(--color-muted)" }}>
                (keyakinan {Math.round(e.confidence * 100)}%)
              </span>
            </li>
          ))}
        </ul>
      )}

      <div style={{ fontSize: "var(--text-xs)", color: "var(--color-muted)" }}>
        {note}
      </div>
    </div>
  );
}
