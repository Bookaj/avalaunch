import React, { useEffect, useMemo, useRef, useState } from "react";
import {
  ReactFlow,
  Background,
  Controls,
  MiniMap,
  type Node,
  type Edge,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";
import { AlertTriangle, RefreshCw, Activity, Layers, ChevronRight, ChevronDown } from "lucide-react";
import { useNixDockStore } from "../store";
import { api } from "../api";
import type { DependencyColor, WorkflowNode } from "../types";

const SPACE_STYLES: Record<string, string> = {
  config: "border-amber-500 bg-amber-50/85 dark:bg-amber-950/35",
  disk: "border-blue-500 bg-blue-50/85 dark:bg-blue-950/35",
  pipeline: "border-emerald-500/70 bg-white dark:bg-[#252526]",
};

const SPACE_PILLS: Record<string, string> = {
  config: "bg-amber-500/20 text-amber-800 dark:text-amber-200",
  disk: "bg-blue-500/20 text-blue-800 dark:text-blue-200",
  pipeline: "bg-emerald-500/20 text-emerald-800 dark:text-emerald-200",
};

const DEP_BADGE_COLORS: Record<DependencyColor, string> = {
  build: "bg-sky-500/20 text-sky-700 dark:text-sky-300",
  host: "bg-violet-500/20 text-violet-700 dark:text-violet-300",
  target: "bg-orange-500/20 text-orange-700 dark:text-orange-300",
};

type SpaceFilter = "all" | "config" | "disk" | "bridges";

export const WorkflowCanvas: React.FC = () => {
  const {
    repoStatus,
    workflowGraph,
    refreshWorkflowGraph,
    goToErrorLine,
  } = useNixDockStore();

  // Collapsed by default to Host -> Modules -> Gates per Phase 1 decision #3.
  const [expanded, setExpanded] = useState(false);
  const [spaceFilter, setSpaceFilter] = useState<SpaceFilter>("all");
  const [depFilter, setDepFilter] = useState<DependencyColor | "all">("all");
  const [positions, setPositions] = useState<Record<string, { x: number; y: number }>>({});
  const [selectedNode, setSelectedNode] = useState<WorkflowNode | null>(null);
  const [profilerMsg, setProfilerMsg] = useState<string | null>(null);
  const workerRef = useRef<Worker | null>(null);
  const reqIdRef = useRef(0);

  useEffect(() => {
    refreshWorkflowGraph();
  }, [refreshWorkflowGraph, repoStatus?.path]);

  useEffect(() => {
    if (!repoStatus?.path) return;
    api
      .loadWorkflowLayout(repoStatus.path)
      .then((saved) => {
        if (saved?.positions && Object.keys(saved.positions).length > 0) {
          setPositions((prev) => ({ ...saved.positions, ...prev }));
        }
      })
      .catch(() => {});
  }, [repoStatus?.path]);

  // Visible IR subset (collapsed summary vs full 4-layer graph).
  const { visibleNodes, visibleEdges } = useMemo(() => {
    if (!workflowGraph) return { visibleNodes: [], visibleEdges: [] };
    if (!expanded) {
      const hostNode = workflowGraph.nodes.find((n) => n.kind === "host");
      const manifestNode = workflowGraph.nodes.find((n) => n.kind === "import_manifest");
      const switchNode = workflowGraph.nodes.find((n) => n.kind === "switch");
      const dryNode = workflowGraph.nodes.find((n) => n.kind === "dry_build");
      const modCount = workflowGraph.nodes.filter((n) => n.layer === "composition").length;

      const summaryNodes: WorkflowNode[] = [];
      if (hostNode) summaryNodes.push(hostNode);
      if (manifestNode) {
        summaryNodes.push({
          ...manifestNode,
          label: `Modules (${modCount})`,
          subtitle: "Click 'Expand all layers' to inspect CST nodes",
        });
      }
      if (dryNode) summaryNodes.push(dryNode);
      if (switchNode) summaryNodes.push(switchNode);

      const summaryEdges = [
        hostNode && manifestNode
          ? { id: "s1", source: hostNode.id, target: manifestNode.id, label: "imports", edge_kind: "intra_config" as const, dep_color: null, conflict: false }
          : null,
        manifestNode && dryNode
          ? { id: "s2", source: manifestNode.id, target: dryNode.id, label: "dry-build", edge_kind: "gate" as const, dep_color: null, conflict: false }
          : null,
        dryNode && switchNode
          ? { id: "s3", source: dryNode.id, target: switchNode.id, label: "gate", edge_kind: "gate" as const, dep_color: null, conflict: workflowGraph.has_conflict }
          : null,
      ].filter((e): e is NonNullable<typeof e> => Boolean(e));

      return { visibleNodes: summaryNodes, visibleEdges: summaryEdges };
    }

    const filtered = workflowGraph.nodes.filter((n) => {
      if (spaceFilter === "config" && n.space !== "config") return false;
      if (spaceFilter === "disk" && n.space !== "disk") return false;
      if (depFilter === "all") return true;
      return n.dep_colors.includes(depFilter) || n.layer === "execution";
    });
    const allowed = new Set(filtered.map((n) => n.id));
    const edges = workflowGraph.edges.filter((e) => {
      if (spaceFilter === "bridges" && e.edge_kind !== "symlink_bridge") return false;
      return allowed.has(e.source) && allowed.has(e.target);
    });
    return { visibleNodes: filtered, visibleEdges: edges };
  }, [workflowGraph, expanded, spaceFilter, depFilter]);

  // Bidirectional cross-layer highlight set for the selected node.
  const highlightedIds = useMemo(() => {
    if (!selectedNode) return null;
    const set = new Set<string>([selectedNode.id]);
    for (const e of visibleEdges) {
      if (e.source === selectedNode.id) set.add(e.target);
      if (e.target === selectedNode.id) set.add(e.source);
    }
    return set;
  }, [selectedNode, visibleEdges]);

  // Off-main-thread ELK.js layout worker.
  useEffect(() => {
    if (visibleNodes.length === 0) return;
    if (!workerRef.current) {
      workerRef.current = new Worker(
        new URL("../workers/elkLayout.worker.ts", import.meta.url),
        { type: "module" }
      );
      workerRef.current.onmessage = (ev: MessageEvent<{ requestId: number; positions: Record<string, { x: number; y: number }> }>) => {
        if (ev.data.requestId === reqIdRef.current) {
          setPositions(ev.data.positions);
        }
      };
    }
    const id = ++reqIdRef.current;
    workerRef.current.postMessage({
      requestId: id,
      nodes: visibleNodes.map((n) => ({ id: n.id, width: 196, height: 64 })),
      edges: visibleEdges.map((e) => ({ id: e.id, source: e.source, target: e.target })),
    });
  }, [visibleNodes, visibleEdges]);

  useEffect(() => {
    return () => {
      workerRef.current?.terminate();
      workerRef.current = null;
    };
  }, []);

  const rfNodes: Node[] = useMemo(
    () =>
      visibleNodes.map((n, idx) => {
        const dimmed = highlightedIds !== null && !highlightedIds.has(n.id);
        const spaceClass =
          n.sync_state === "conflict"
            ? "border-red-500 bg-red-50/80 dark:bg-red-950/35"
            : SPACE_STYLES[n.space] ?? SPACE_STYLES.pipeline;
        return {
          id: n.id,
          position: positions[n.id] ?? { x: (idx % 4) * 230, y: Math.floor(idx / 4) * 100 },
          style: dimmed ? { opacity: 0.28 } : undefined,
          data: {
            label: (
              <div className="text-left leading-tight">
                <div className="flex items-center justify-between gap-1">
                  <span className="text-[11px] font-semibold truncate">{n.label}</span>
                  {n.sync_state === "conflict" && (
                    <AlertTriangle className="w-3 h-3 text-red-500 shrink-0" />
                  )}
                </div>
                <div className="text-[10px] text-gray-500 dark:text-gray-400 truncate mt-0.5">
                  {n.subtitle}
                </div>
                <div className="flex flex-wrap gap-1 mt-1">
                  <span className={`px-1 rounded text-[9px] font-semibold uppercase ${SPACE_PILLS[n.space] ?? SPACE_PILLS.pipeline}`}>
                    {n.space === "config" ? "CONFIG" : n.space === "disk" ? "DISK" : "GATE"}
                  </span>
                  {n.runtime_badge && (
                    <span className="px-1 rounded text-[9px] bg-gray-200 dark:bg-neutral-700 font-medium">
                      {n.runtime_badge}
                    </span>
                  )}
                  {n.dep_colors.map((c) => (
                    <span
                      key={c}
                      className={`px-1 rounded text-[9px] font-medium ${DEP_BADGE_COLORS[c]}`}
                    >
                      {c}
                    </span>
                  ))}
                </div>
              </div>
            ),
          },
          className: `rounded-[5px] border-2 px-2.5 py-2 w-[196px] shadow-sm text-[#1a1a1a] dark:text-[#e5e5e5] transition-opacity ${spaceClass}`,
        };
      }),
    [visibleNodes, positions, highlightedIds]
  );

  const rfEdges: Edge[] = useMemo(
    () =>
      visibleEdges.map((e) => {
        const isBridge = e.edge_kind === "symlink_bridge";
        const isConfig = e.edge_kind === "intra_config";
        const isDisk = e.edge_kind === "intra_disk";
        const active =
          highlightedIds === null ||
          (highlightedIds.has(e.source) && highlightedIds.has(e.target));
        const stroke = e.conflict
          ? "#ef4444"
          : isConfig
            ? "#d97706"
            : isDisk
              ? "#2563eb"
              : "#64748b";
        return {
          id: e.id,
          source: e.source,
          target: e.target,
          label: e.label,
          animated: e.conflict || isBridge,
          style: {
            stroke,
            strokeWidth: e.conflict ? 2.2 : isBridge ? 1.8 : 1.4,
            strokeDasharray: isBridge ? "5 4" : undefined,
            opacity: active ? 1 : 0.18,
          },
          labelStyle: { fontSize: 9, fill: stroke },
        };
      }),
    [visibleEdges, highlightedIds]
  );

  const handleEvalProfiler = async () => {
    const res = await api.dispatchWorkflowOpcode(
      "nix_eval_profiler",
      workflowGraph?.has_conflict ? "conflict" : "synced"
    );
    setProfilerMsg(res.resolved_command || res.message);
  };

  return (
    <div className="flex-1 min-h-0 flex flex-col bg-[#f8f9fa] dark:bg-[#1a1a1a]">
      {/* Compact top control bar */}
      <div className="px-3 py-1.5 border-b border-gray-300 dark:border-neutral-700 bg-white dark:bg-[#252526] flex items-center justify-between gap-2 text-xs flex-wrap">
        <div className="flex items-center gap-2">
          <button
            onClick={() => setExpanded((v) => !v)}
            className="h-6 px-2 rounded border border-gray-300 dark:border-neutral-600 flex items-center gap-1 hover:border-[#0067c0]"
          >
            {expanded ? <ChevronDown className="w-3 h-3" /> : <ChevronRight className="w-3 h-3" />}
            <Layers className="w-3 h-3" />
            <span>{expanded ? "Collapse to Summary" : "Expand all layers"}</span>
          </button>

          {expanded && (
            <div className="flex items-center gap-1 flex-wrap">
              {(
                [
                  ["all", "All"],
                  ["config", "Config (Yellow)"],
                  ["disk", "Disk (Blue)"],
                  ["bridges", "Symlink Bridges"],
                ] as const
              ).map(([key, label]) => (
                <button
                  key={key}
                  onClick={() => setSpaceFilter(key)}
                  className={`h-6 px-2 rounded border text-[11px] font-medium ${
                    spaceFilter === key
                      ? key === "config"
                        ? "bg-amber-500 text-white border-amber-500"
                        : key === "disk"
                          ? "bg-blue-600 text-white border-blue-600"
                          : "bg-[#0067c0] text-white border-[#0067c0]"
                      : "border-gray-300 dark:border-neutral-600 hover:border-[#0067c0]"
                  }`}
                >
                  {label}
                </button>
              ))}
              <span className="text-gray-300 dark:text-neutral-600 mx-0.5">|</span>
              {(["all", "build", "host", "target"] as const).map((c) => (
                <button
                  key={c}
                  onClick={() => setDepFilter(c)}
                  className={`h-6 px-2 rounded border text-[11px] ${
                    depFilter === c
                      ? "bg-[#0067c0] text-white border-[#0067c0]"
                      : "border-gray-300 dark:border-neutral-600 hover:border-[#0067c0]"
                  }`}
                >
                  {c}
                </button>
              ))}
            </div>
          )}

          {workflowGraph && (
            <span className="text-[11px] text-gray-500 dark:text-gray-400">
              rev {workflowGraph.revision}
              {workflowGraph.cache_hit ? " (memo hit)" : ""} · {workflowGraph.profiling.total_nodes} nodes
            </span>
          )}
        </div>

        <div className="flex items-center gap-1.5">
          {workflowGraph?.has_conflict && (
            <span className="px-2 py-0.5 rounded bg-red-500/15 text-red-600 dark:text-red-400 font-medium text-[11px] flex items-center gap-1">
              <AlertTriangle className="w-3 h-3" />
              {workflowGraph.conflict_node_ids.length} conflict(s) — Switch blocked
            </span>
          )}
          <button
            onClick={handleEvalProfiler}
            title="Opt-in: prepare --eval-profiler flamegraph command"
            className="h-6 px-2 rounded border border-gray-300 dark:border-neutral-600 hover:border-[#0067c0] flex items-center gap-1 text-[11px]"
          >
            <Activity className="w-3 h-3" />
            <span>Eval Profiler (opt-in)</span>
          </button>
          <button
            onClick={() => refreshWorkflowGraph()}
            className="h-6 px-2 rounded border border-gray-300 dark:border-neutral-600 hover:border-[#0067c0] flex items-center gap-1 text-[11px]"
          >
            <RefreshCw className="w-3 h-3" />
            <span>Refresh</span>
          </button>
        </div>
      </div>

      {profilerMsg && (
        <div className="px-3 py-1 bg-sky-50 dark:bg-sky-950/30 border-b border-sky-200 dark:border-sky-800 text-[11px] font-mono flex items-center justify-between gap-2">
          <span className="truncate">{profilerMsg}</span>
          <button onClick={() => setProfilerMsg(null)} className="text-sky-600 hover:underline shrink-0">
            Dismiss
          </button>
        </div>
      )}

      {/* Main canvas */}
      <div className="flex-1 min-h-0 relative">
        <ReactFlow
          nodes={rfNodes}
          edges={rfEdges}
          fitView
          onlyRenderVisibleElements
          onNodeClick={(_, node) => {
            const found = visibleNodes.find((n) => n.id === node.id) ?? null;
            setSelectedNode(found);
            if (found?.provenance.file_path && found.provenance.line) {
              goToErrorLine(found.provenance.file_path, found.provenance.line);
            }
          }}
        >
          <Background gap={16} size={1} />
          <Controls />
          <MiniMap
            pannable
            zoomable
            style={{ backgroundColor: "#1f2937", border: "1px solid #374151" }}
            maskColor="rgba(17, 24, 39, 0.72)"
            nodeColor="#60a5fa"
          />
        </ReactFlow>

        {selectedNode && (
          <div className="absolute bottom-3 right-3 w-72 rounded-[6px] border border-gray-300 dark:border-neutral-700 bg-white/95 dark:bg-[#252526]/95 shadow-lg p-2.5 text-xs">
            <div className="flex items-center justify-between gap-2 font-semibold">
              <span className="truncate">{selectedNode.label}</span>
              <button
                onClick={() => setSelectedNode(null)}
                className="text-gray-400 hover:text-gray-600 text-[11px]"
              >
                ×
              </button>
            </div>
            <div className="text-[11px] text-gray-500 dark:text-gray-400 mt-1 break-all">
              {selectedNode.provenance.file_path}
              {selectedNode.provenance.line ? `:${selectedNode.provenance.line}` : ""}
            </div>
            {selectedNode.provenance.cst_byte_range && (
              <div className="text-[10px] font-mono text-gray-400 mt-0.5">
                CST bytes: {selectedNode.provenance.cst_byte_range[0]}..{selectedNode.provenance.cst_byte_range[1]}
              </div>
            )}
            {selectedNode.detail && (
              <div className="text-[11px] mt-1.5 text-gray-700 dark:text-gray-300">
                {selectedNode.detail}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
