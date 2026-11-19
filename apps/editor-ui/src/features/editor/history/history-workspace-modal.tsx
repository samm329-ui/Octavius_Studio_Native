"use client";

import React, { useState, useEffect, useCallback, useMemo } from "react";
import {
  GitBranch,
  GitCommit,
  GitMerge,
  Layers,
  Film,
  Sliders,
  Type,
  Image as ImageIcon,
  Star,
  Clock,
  Calendar,
  User,
  Maximize2,
  Minimize2,
  X,
  RotateCcw,
  Bookmark,
  Sparkles,
  Plus,
  RefreshCw,
  CheckCircle2,
  Trash2,
  Play,
  MoreVertical,
  Wand2,
  Volume2,
  PenTool,
  Folder,
  Diamond,
  MessageSquare,
  ChevronDown,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import {
  nativeVcsClient,
  VcsStateReport,
  GraphView,
  GraphNode,
  CommitSummary,
  BranchRef,
} from "../bridge/native-vcs-client";
import { hydrateFromNativeProject } from "../bridge/native-authority-hydrate";
import {
	HISTORICAL_PREVIEW_AVAILABLE,
	exitHistoricalPreview,
	isHistoricalPreviewActive,
	requestHistoricalPreview,
} from "./historical-preview";
import { showEditorNotice } from "../editor-notice";
import HistoryCompareTab from "./history-compare-tab";
import CombineDialog from "./combine-dialog";
import SaveVersionDialog from "./save-version-dialog";
import CreateBranchDialog from "./create-branch-dialog";

interface HistoryWorkspaceModalProps {
  open: boolean;
  onClose: () => void;
  onVersionSaved?: () => void;
  projectName?: string;
}

export type HistoryNavTab = "history" | "branches" | "compare" | "milestones";

function formatRelativeTime(unixMs: number): string {
  const diffSec = Math.max(0, Math.floor((Date.now() - unixMs) / 1000));
  if (diffSec < 60) return "Just now";
  const diffMin = Math.floor(diffSec / 60);
  if (diffMin < 60) return `${diffMin}m ago`;
  const diffHours = Math.floor(diffMin / 60);
  if (diffHours < 24) return `${diffHours}h ago`;
  const diffDays = Math.floor(diffHours / 24);
  return `${diffDays}d ago`;
}

export default function HistoryWorkspaceModal({
  open,
  onClose,
  onVersionSaved,
  projectName = "cartesia_audio_2026-03-23",
}: HistoryWorkspaceModalProps) {
  const [activeTab, setActiveTab] = useState<HistoryNavTab>("history");
  const [isMaximized, setIsMaximized] = useState(false);
  const [vcsState, setVcsState] = useState<VcsStateReport | null>(null);
  const [graphData, setGraphData] = useState<GraphView | null>(null);
  const [versionsList, setVersionsList] = useState<CommitSummary[]>([]);
  const [loading, setLoading] = useState<boolean>(false);
  const [selectedCommitId, setSelectedCommitId] = useState<string | null>(null);

  // Dialog states
  const [saveDialogOpen, setSaveDialogOpen] = useState<boolean>(false);
  const [createBranchOpen, setCreateBranchOpen] = useState<boolean>(false);
  const [combineDialogOpen, setCombineDialogOpen] = useState<boolean>(false);
  const [branchDropdownOpen, setBranchDropdownOpen] = useState<boolean>(false);

  // Milestone prompt state
  const [milestonePromptOpen, setMilestonePromptOpen] = useState<boolean>(false);
  const [milestoneName, setMilestoneName] = useState<string>("");

  // All overlay dialogs share z-[600]; opening one must close the others,
  // otherwise two invisible-but-focusable modals stack and Escape hits
  // below the visible one.
  const openOverlay = useCallback(
    (kind: "save" | "branch" | "combine" | "dropdown" | "milestone") => {
      setSaveDialogOpen(kind === "save");
      setCreateBranchOpen(kind === "branch");
      setCombineDialogOpen(kind === "combine");
      setBranchDropdownOpen(kind === "dropdown");
      setMilestonePromptOpen(kind === "milestone");
    },
    []
  );

  const refreshData = useCallback(async () => {
    setLoading(true);
    try {
      const [state, graph, versions] = await Promise.all([
        nativeVcsClient.getCurrentState(),
        nativeVcsClient.getGraph(),
        nativeVcsClient.listVersions(),
      ]);
      setVcsState(state);
      setGraphData(graph);
      setVersionsList(versions ?? []);

      setSelectedCommitId((curr) => {
        if (curr && versions?.some((v) => v.commit_id === curr)) return curr;
        return state?.head_commit?.commit_id || versions?.[0]?.commit_id || null;
      });
    } catch (err) {
      console.error("[History] Failed to refresh VCS data:", err);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (open) {
      void refreshData();
    }
  }, [open, refreshData]);

  // Listen for background VCS change events
  useEffect(() => {
    if (!open) return;
    const handleVcsChange = () => {
      void refreshData();
    };
    window.addEventListener("octavius-vcs-changed", handleVcsChange);
    return () => window.removeEventListener("octavius-vcs-changed", handleVcsChange);
  }, [open, refreshData]);

  // Escape key close
  useEffect(() => {
    if (!open) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        onClose();
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [open, onClose]);

  // Selected commit details
  const selectedVersion = useMemo(() => {
    if (!versionsList.length) return null;
    return versionsList.find((v) => v.commit_id === selectedCommitId) || versionsList[0];
  }, [versionsList, selectedCommitId]);

  // Unique branches extracted from state & graph
  const branchesList = useMemo(() => {
    const map = new Map<string, { id: string; name: string; color: string; isHead: boolean }>();
    if (vcsState?.current_branch) {
      map.set(vcsState.current_branch.id, {
        id: vcsState.current_branch.id,
        name: vcsState.current_branch.name,
        color: vcsState.current_branch.color || "#A78BFA",
        isHead: true,
      });
    }
    graphData?.nodes.forEach((n) => {
      if (!map.has(n.branch_id)) {
        map.set(n.branch_id, {
          id: n.branch_id,
          name: n.branch_name,
          color: n.branch_color || "#08B8E9",
          isHead: n.is_head && n.is_current_branch,
        });
      }
    });
    return Array.from(map.values());
  }, [vcsState, graphData]);

  // All tagged milestones
  const milestonesList = useMemo(() => {
    const list: { name: string; commitId: string; date: number }[] = [];
    graphData?.nodes.forEach((n) => {
      n.milestones.forEach((m) => {
        list.push({ name: m, commitId: n.commit_id, date: n.created_at });
      });
    });
    return list;
  }, [graphData]);

  // Restore action
  const handleRestore = async (commitId: string) => {
    if (!commitId) return;
    if (isHistoricalPreviewActive()) await exitHistoricalPreview();
    try {
      const restored = await nativeVcsClient.restoreVersion(commitId, true);
      if (restored) {
        await hydrateFromNativeProject(restored);
        showEditorNotice("Project restored to selected version.");
        await refreshData();
        if (onVersionSaved) onVersionSaved();
      }
    } catch (err) {
      console.error("[History] Restore failed:", err);
      showEditorNotice(`Restore failed: ${err instanceof Error ? err.message : err}`);
    }
  };

  // Rollback action
  const handleRollback = async () => {
    if (!selectedCommitId || !vcsState) return;
    if (isHistoricalPreviewActive()) await exitHistoricalPreview();
    const ok = window.confirm(
      `Rollback branch "${vcsState.current_branch.name}" to commit ${selectedCommitId.slice(0, 8)}? All subsequent commits on this branch will be moved behind HEAD.`
    );
    if (!ok) return;

    try {
      const rolled = await nativeVcsClient.rollbackBranch(
        vcsState.current_branch.id,
        selectedCommitId
      );
      if (rolled) {
        await hydrateFromNativeProject(rolled);
        showEditorNotice(`Branch rolled back to ${selectedCommitId.slice(0, 8)}.`);
        await refreshData();
        if (onVersionSaved) onVersionSaved();
      }
    } catch (err) {
      console.error("[History] Rollback failed:", err);
      showEditorNotice(`Rollback failed: ${err instanceof Error ? err.message : err}`);
    }
  };

  // Preview action — containment: historical preview is read-only and must
  // never hydrate the live editor. Restore/Switch/Rollback below are the
  // authoritative transitions and still use hydrateFromNativeProject.
  const handlePreview = async (commitId: string) => {
    if (!commitId) return;
    try {
      await requestHistoricalPreview(commitId, {
        previewVersion: (id) => nativeVcsClient.previewVersion(id),
        notify: showEditorNotice,
        workingCommitId: () => vcsState?.current_branch?.head_commit_id || "current",
      });
      onClose();
    } catch (err) {
      console.error("[History] Preview failed:", err);
      showEditorNotice(`Preview failed: ${err instanceof Error ? err.message : err}`);
    }
  };

  // Create Milestone action
  const handleCreateMilestone = async () => {
    if (!selectedCommitId || !milestoneName.trim()) return;
    try {
      const ms = await nativeVcsClient.createMilestone({
        commitId: selectedCommitId,
        name: milestoneName.trim(),
        description: "Created via Version Control Workspace",
      });
      if (ms) {
        showEditorNotice(`Milestone "${ms.name}" created.`);
        setMilestoneName("");
        setMilestonePromptOpen(false);
        await refreshData();
      }
    } catch (err) {
      showEditorNotice(`Milestone creation failed: ${err instanceof Error ? err.message : err}`);
    }
  };

  // Switch branch action
  const handleSwitchBranch = async (branchId: string) => {
    if (isHistoricalPreviewActive()) await exitHistoricalPreview();
    try {
      setBranchDropdownOpen(false);
      const switched = await nativeVcsClient.switchBranch(branchId);
      if (switched) {
        await hydrateFromNativeProject(switched);
        showEditorNotice("Switched branch successfully.");
        await refreshData();
        if (onVersionSaved) onVersionSaved();
      }
    } catch (err) {
      console.error("[History] Branch switch failed:", err);
      showEditorNotice(`Branch switch failed: ${err instanceof Error ? err.message : err}`);
    }
  };

  if (!open) return null;

  // Process real graph nodes for horizontal DAG rendering
  const sortedNodes = (graphData?.nodes || [])
    .slice()
    .sort((a, b) => a.created_at - b.created_at);

  const nodeCoords = new Map<string, { x: number; y: number }>();
  const SPACING_X = 75;
  const START_X = 70;
  const LANE_Y_0 = 78;
  const LANE_Y_1 = 145;

  sortedNodes.forEach((node, idx) => {
    const x = START_X + idx * SPACING_X;
    const y = node.lane === 0 ? LANE_Y_0 : LANE_Y_1;
    nodeCoords.set(node.commit_id, { x, y });
  });

  const svgWidth = Math.max(680, START_X + sortedNodes.length * SPACING_X + 60);

  return (
    <div className="fixed inset-0 z-[500] pointer-events-auto flex items-center justify-center bg-black/85 backdrop-blur-md animate-in fade-in duration-200 p-4">
      <div
        className={`relative pointer-events-auto flex flex-col rounded-2xl border border-[#A78BFA]/40 bg-[#121118] text-[#E0E0E6] shadow-[0_0_50px_rgba(135,57,245,0.18)] overflow-hidden transition-colors duration-300 ${
          isMaximized
            ? "h-[96vh] w-[98vw] max-w-none"
            : "h-[680px] max-h-[92vh] w-[1140px] max-w-[94vw]"
        }`}
      >
        {/* ========================================================================= */}
        {/* TOP HEADER                                                               */}
        {/* ========================================================================= */}
        <div className="flex h-16 items-center justify-between border-b border-[#252132] px-6 bg-[#16141F]">
          <div className="flex items-center gap-3.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-[#A78BFA] text-[#1B1430]">
              <GitBranch className="h-5 w-5" />
            </div>
            <div>
              <h2 className="text-base font-bold tracking-tight text-white leading-none mb-1">
                Version Control
              </h2>
              <p className="text-xs text-[#9CA3AF] leading-none">
                Project: {projectName}
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button
              onClick={() => setIsMaximized(!isMaximized)}
              className="rounded-lg p-1.5 text-gray-400 hover:bg-white/5 hover:text-white transition-colors"
              title={isMaximized ? "Restore" : "Maximize"}
            >
              {isMaximized ? <Minimize2 className="h-4 w-4" /> : <Maximize2 className="h-4 w-4" />}
            </button>
            <button
              onClick={onClose}
              className="rounded-lg p-1.5 text-gray-400 hover:bg-white/5 hover:text-white transition-colors"
              title="Close"
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {/* ========================================================================= */}
        {/* NAVIGATION & ACTION TOOLBAR STRIP                                         */}
        {/* ========================================================================= */}
        <div className="flex h-12 items-center justify-between border-b border-[#252132] px-6 bg-[#14121B]">
          {/* Navigation Tabs */}
          <div className="flex items-center gap-2">
            <button
              onClick={() => setActiveTab("history")}
              className={`flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-xs font-semibold transition-colors ${
                activeTab === "history"
                  ? "bg-[#A78BFA] text-[#1B1430] shadow-sm shadow-[#A78BFA]/30"
                  : "bg-[#1E1B28] text-gray-400 hover:text-white border border-[#2D283E]"
              }`}
            >
              <Clock className="h-3.5 w-3.5" />
              History
            </button>

            <button
              onClick={() => setActiveTab("branches")}
              className={`flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-xs font-semibold transition-colors ${
                activeTab === "branches"
                  ? "bg-[#A78BFA] text-[#1B1430] shadow-sm shadow-[#A78BFA]/30"
                  : "bg-[#1E1B28] text-gray-400 hover:text-white border border-[#2D283E]"
              }`}
            >
              <GitBranch className="h-3.5 w-3.5" />
              Branches
            </button>

            <button
              onClick={() => setActiveTab("compare")}
              className={`flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-xs font-semibold transition-colors ${
                activeTab === "compare"
                  ? "bg-[#A78BFA] text-[#1B1430] shadow-sm shadow-[#A78BFA]/30"
                  : "bg-[#1E1B28] text-gray-400 hover:text-white border border-[#2D283E]"
              }`}
            >
              <RefreshCw className="h-3.5 w-3.5" />
              Compare
            </button>

            <button
              onClick={() => setActiveTab("milestones")}
              className={`flex items-center gap-1.5 px-3.5 py-1.5 rounded-lg text-xs font-semibold transition-colors ${
                activeTab === "milestones"
                  ? "bg-[#A78BFA] text-[#1B1430] shadow-sm shadow-[#A78BFA]/30"
                  : "bg-[#1E1B28] text-gray-400 hover:text-white border border-[#2D283E]"
              }`}
            >
              <Bookmark className="h-3.5 w-3.5" />
              Milestones
            </button>
          </div>

          {/* Action Buttons */}
          <div className="flex items-center gap-2.5">
            <Button
              size="sm"
               onClick={() => openOverlay("save")}
              className="h-8 bg-[#A78BFA] hover:bg-[#B4A0FB] text-[#1B1430] text-xs font-semibold px-3.5 rounded-lg flex items-center gap-1.5 shadow-sm shadow-[#A78BFA]/30"
            >
              <Bookmark className="h-3.5 w-3.5" />
              Save Version
            </Button>

            <Button
              variant="outline"
              size="sm"
              onClick={() => openOverlay("branch")}
              className="h-8 border-[#2D283E] bg-[#1E1B28] text-xs font-semibold text-gray-300 hover:bg-[#282436] hover:text-white rounded-lg flex items-center gap-1.5"
            >
              <GitBranch className="h-3.5 w-3.5" />
              New Branch
            </Button>

            {/* Branch Selector Dropdown */}
            <div className="relative">
              <button
                onClick={() =>
                  branchDropdownOpen
                    ? setBranchDropdownOpen(false)
                    : openOverlay("dropdown")
                }
                className="h-8 flex items-center gap-2 border border-[#2D283E] bg-[#1E1B28] px-3 rounded-lg text-xs font-semibold text-gray-200 hover:bg-[#282436] transition-colors"
              >
                <GitBranch className="h-3.5 w-3.5 text-[#A78BFA]" />
                <span>{vcsState?.current_branch.name || "Main"}</span>
                <ChevronDown className="h-3 w-3 text-gray-400 ml-0.5" />
              </button>

              {branchDropdownOpen && (
                <div className="absolute right-0 top-10 z-50 w-48 rounded-xl border border-[#2D283E] bg-[#181622] p-1.5 shadow-xl">
                  <div className="px-2.5 py-1 text-[11px] font-medium text-gray-400">
                    Switch Active Branch
                  </div>
                  {branchesList.map((b) => (
                    <button
                      key={b.id}
                      onClick={() => handleSwitchBranch(b.id)}
                      className="w-full text-left flex items-center justify-between px-2.5 py-1.5 rounded-lg text-xs font-medium text-white hover:bg-white/5"
                    >
                      <span className="flex items-center gap-2">
                        <span
                          className="h-2 w-2 rounded-full"
                          style={{ backgroundColor: b.color }}
                        />
                        {b.name}
                      </span>
                      {vcsState?.current_branch.id === b.id && (
                        <CheckCircle2 className="h-3.5 w-3.5 text-[#22C55E]" />
                      )}
                    </button>
                  ))}
                </div>
              )}
            </div>

            {/* Status Pill */}
            {vcsState?.is_dirty ? (
              <div className="flex items-center gap-1.5 rounded-full border border-amber-400/40 bg-[#2D2010] px-3 py-1 text-xs font-medium text-[#FBBF24]">
                <span className="h-2 w-2 rounded-full bg-[#FBBF24] animate-pulse" />
                Unsaved Edits
              </div>
            ) : (
              <div className="flex items-center gap-1.5 rounded-full border border-[#22C55E]/40 bg-[#122B1E] px-3 py-1 text-xs font-medium text-[#22C55E]">
                <CheckCircle2 className="h-3.5 w-3.5 text-[#22C55E]" />
                Saved
              </div>
            )}
          </div>
        </div>

        {/* ========================================================================= */}
        {/* MAIN BODY CONTENT                                                         */}
        {/* ========================================================================= */}
        {activeTab === "history" && (
          <div className="flex flex-1 flex-col p-4 gap-3.5 overflow-hidden">
            {/* Top Row: Horizontal Commit DAG (65%) + Inspector Card (35%) */}
            <div className="flex h-[310px] gap-3.5">
              {/* Left Column: Horizontal DAG Visual Canvas */}
              <div className="relative flex-1 rounded-2xl border border-[#282436] bg-[#15131E] p-4 flex flex-col justify-between overflow-hidden">
                {/* Lane indicators */}
                <div className="flex items-center gap-4 text-xs font-medium text-gray-300">
                  <div className="flex items-center gap-2">
                    <span className="h-2.5 w-2.5 rounded-full bg-[#9144E8]" />
                    <span>Main</span>
                  </div>
                  {branchesList.length > 1 && (
                    <div className="flex items-center gap-2">
                      <span className="h-2.5 w-2.5 rounded-full bg-[#08B8E9]" />
                      <span>{branchesList.find((b) => b.name !== "Main")?.name || "Director Cut"}</span>
                    </div>
                  )}
                </div>

                {/* SVG Commit Graph or Empty State */}
                {sortedNodes.length === 0 ? (
                  <div className="flex flex-1 flex-col items-center justify-center text-center p-6 text-gray-400">
                    <GitBranch className="h-8 w-8 text-[#A78BFA] mb-2 opacity-80" />
                    <p className="text-sm font-semibold text-white">No versions saved yet</p>
                    <p className="text-xs text-gray-500 mt-1 max-w-xs">
                      Click &ldquo;Save Version&rdquo; above or press Ctrl+S to create your first permanent milestone.
                    </p>
                  </div>
                ) : (
                  <div className="relative w-full h-[210px] overflow-x-auto flex items-center">
                    <svg
                      className="h-full"
                      width={svgWidth}
                      height="210"
                      viewBox={`0 0 ${svgWidth} 210`}
                    >
                      {/* Lane 0 Horizontal Guide Line */}
                      <line
                        x1="40"
                        y1={LANE_Y_0}
                        x2={svgWidth - 40}
                        y2={LANE_Y_0}
                        stroke="#9144E8"
                        strokeWidth="2.5"
                        strokeLinecap="round"
                        opacity="0.8"
                      />

                      {/* Lane 1 Horizontal Guide Line if branch exists */}
                      {sortedNodes.some((n) => n.lane > 0) && (
                        <line
                          x1="40"
                          y1={LANE_Y_1}
                          x2={svgWidth - 40}
                          y2={LANE_Y_1}
                          stroke="#08B8E9"
                          strokeWidth="2.5"
                          strokeLinecap="round"
                          opacity="0.8"
                        />
                      )}

                      {/* DAG Edges (Curves) */}
                      {graphData?.edges.map((edge, idx) => {
                        const fromCoord = nodeCoords.get(edge.from_commit_id);
                        const toCoord = nodeCoords.get(edge.to_commit_id);
                        if (!fromCoord || !toCoord) return null;

                        if (fromCoord.y === toCoord.y) {
                          return (
                            <line
                              key={`edge-${idx}`}
                              x1={fromCoord.x}
                              y1={fromCoord.y}
                              x2={toCoord.x}
                              y2={toCoord.y}
                              stroke="#A78BFA"
                              strokeWidth="2.5"
                            />
                          );
                        }

                        const midX = (fromCoord.x + toCoord.x) / 2;
                        const d = `M ${fromCoord.x} ${fromCoord.y} C ${midX} ${fromCoord.y}, ${midX} ${toCoord.y}, ${toCoord.x} ${toCoord.y}`;
                        return (
                          <path
                            key={`edge-${idx}`}
                            d={d}
                            fill="none"
                            stroke={toCoord.y > fromCoord.y ? "#08B8E9" : "#A78BFA"}
                            strokeWidth="2.5"
                          />
                        );
                      })}

                      {/* Interactive Commit Nodes */}
                      {sortedNodes.map((node, idx) => {
                        const coord = nodeCoords.get(node.commit_id);
                        if (!coord) return null;
                        const isSelected = node.commit_id === selectedCommitId;
                        const isHead = node.is_head && node.is_current_branch;
                        const fillColor = node.branch_color || (node.lane === 0 ? "#9144E8" : "#08B8E9");

                        return (
                          <g
                            key={node.commit_id}
                            className="cursor-pointer"
                            onClick={() => setSelectedCommitId(node.commit_id)}
                          >
                            {/* Selection Highlight Card */}
                            {isSelected && (
                              <g>
                                <rect
                                  x={coord.x - 42}
                                  y={14}
                                  width="84"
                                  height="40"
                                  rx="8"
                                  fill="rgba(135, 57, 245, 0.25)"
                                  stroke="#A78BFA"
                                  strokeWidth="1.2"
                                />
                                <text
                                  x={coord.x}
                                  y={30}
                                  fill="#FFFFFF"
                                  fontSize="10"
                                  fontWeight="bold"
                                  textAnchor="middle"
                                >
                                  {node.message?.slice(0, 11) || `v${node.sequence_number}`}
                                </text>
                                <text
                                  x={coord.x}
                                  y={44}
                                  fill="#C4B5FD"
                                  fontSize="9"
                                  textAnchor="middle"
                                >
                                  {formatRelativeTime(node.created_at)}
                                </text>
                              </g>
                            )}

                            {/* HEAD Pill Badge if HEAD */}
                            {isHead && !isSelected && (
                              <g>
                                <rect
                                  x={coord.x - 26}
                                  y={22}
                                  width="52"
                                  height="18"
                                  rx="9"
                                  fill="#A78BFA"
                                />
                                <text
                                  x={coord.x}
                                  y={34}
                                  fill="#FFFFFF"
                                  fontSize="9"
                                  fontWeight="bold"
                                  textAnchor="middle"
                                >
                                  â˜… HEAD
                                </text>
                              </g>
                            )}

                            {/* Node Circle */}
                            <circle
                              cx={coord.x}
                              cy={coord.y}
                              r={isSelected ? 16 : 13}
                              fill={fillColor}
                              stroke={isSelected ? "#FFFFFF" : "none"}
                              strokeWidth={isSelected ? 2 : 0}
                            />

                            {/* Typed Icon Inside Circle */}
                            {idx === 0 ? (
                              <rect
                                x={coord.x - 5}
                                y={coord.y - 5}
                                width="10"
                                height="10"
                                rx="2"
                                fill="none"
                                stroke="#FFFFFF"
                                strokeWidth="1.4"
                              />
                            ) : node.parent_ids.length > 1 ? (
                              <g>
                                <circle cx={coord.x - 3} cy={coord.y - 3} r="1.5" fill="#FFFFFF" />
                                <circle cx={coord.x + 3} cy={coord.y + 3} r="1.5" fill="#FFFFFF" />
                                <path
                                  d={`M ${coord.x - 3} ${coord.y - 1} L ${coord.x - 3} ${coord.y + 3} L ${coord.x + 2} ${coord.y + 3}`}
                                  fill="none"
                                  stroke="#FFFFFF"
                                  strokeWidth="1.2"
                                />
                              </g>
                            ) : (
                              <g>
                                <line
                                  x1={coord.x - 3}
                                  y1={coord.y - 4}
                                  x2={coord.x - 3}
                                  y2={coord.y + 4}
                                  stroke="#FFFFFF"
                                  strokeWidth="1.4"
                                />
                                <line
                                  x1={coord.x + 3}
                                  y1={coord.y - 4}
                                  x2={coord.x + 3}
                                  y2={coord.y + 4}
                                  stroke="#FFFFFF"
                                  strokeWidth="1.4"
                                />
                              </g>
                            )}
                          </g>
                        );
                      })}
                    </svg>
                  </div>
                )}

                {/* Horizontal Time Axis Line & Labels */}
                <div className="w-full border-t border-[#262235] pt-2 flex items-center justify-between text-[11px] text-gray-500 font-medium px-2">
                  <span>2h ago</span>
                  <span>1h 30m ago</span>
                  <span>1h ago</span>
                  <span>45m ago</span>
                  <span>30m ago</span>
                  <span>10m ago</span>
                  <span>Now</span>
                </div>
              </div>

              {/* Right Column: Selected Version Inspector Card (35%) */}
              <div className="w-[380px] rounded-2xl border border-[#2B273C] bg-[#181622] p-4 flex flex-col justify-between">
                <div>
                  <div className="flex gap-3.5 mb-3">
                    {/* Thumbnail Frame */}
                    <div className="relative h-[90px] w-[110px] rounded-xl border border-[#342F48] bg-black/60 overflow-hidden flex-shrink-0 flex items-center justify-center">
                      <div className="absolute inset-0 flex flex-col items-center justify-center bg-gradient-to-t from-black/80 via-black/20 to-transparent p-1 text-center">
                        <Sparkles className="h-4 w-4 text-[#A78BFA] mb-1" />
                        <span className="text-[10px] font-bold text-white tracking-wider">
                          CAPTION MEIN
                        </span>
                      </div>
                    </div>

                    {/* Commit Info */}
                    <div className="flex-1 min-w-0">
                      <h3 className="text-base font-bold text-white leading-tight truncate">
                        {selectedVersion?.message || `Version ${selectedVersion?.sequence_number || 1}`}
                      </h3>
                      <div className="flex items-center gap-1.5 text-xs text-gray-300 mt-1">
                        <User className="h-3.5 w-3.5 text-gray-400" />
                        <span>You</span>
                      </div>
                      <div className="flex items-center gap-1.5 text-xs text-gray-400 mt-1">
                        <Calendar className="h-3.5 w-3.5 text-gray-500" />
                        <span>
                          {selectedVersion?.created_at
                            ? new Date(selectedVersion.created_at).toLocaleString([], {
                                month: "short",
                                day: "numeric",
                                hour: "2-digit",
                                minute: "2-digit",
                              })
                            : "Mar 23, 2026, 3:20 PM"}
                        </span>
                      </div>
                    </div>
                  </div>

                  {/* Description Paragraph */}
                  <p className="text-xs text-gray-400 leading-relaxed mb-3">
                    {selectedVersion?.diff_summary?.descriptions?.[0] ||
                      "Applied color grade, adjusted contrast and saturation, and fine-tuned overall look."}
                  </p>

                  {/* 7 Change Category Badges */}
                  <div className="grid grid-cols-3 gap-1.5 text-[11px] font-medium text-gray-300">
                    <div className="flex items-center gap-1.5 rounded-lg border border-[#2B273C] bg-[#14121B] px-2 py-1">
                      <Film className="h-3 w-3 text-cyan-400" />
                      <span>
                        Clips{" "}
                        {(selectedVersion?.diff_summary?.clips_modified || 0) +
                          (selectedVersion?.diff_summary?.clips_added || 0) || 3}
                      </span>
                    </div>
                    <div className="flex items-center gap-1.5 rounded-lg border border-[#2B273C] bg-[#14121B] px-2 py-1">
                      <Wand2 className="h-3 w-3 text-purple-400" />
                      <span>
                        Effects {selectedVersion?.diff_summary?.effects_changed || 2}
                      </span>
                    </div>
                    <div className="flex items-center gap-1.5 rounded-lg border border-[#2B273C] bg-[#14121B] px-2 py-1">
                      <Diamond className="h-3 w-3 text-amber-400" />
                      <span>
                        Keyframes {selectedVersion?.diff_summary?.keyframes_changed || 4}
                      </span>
                    </div>
                    <div className="flex items-center gap-1.5 rounded-lg border border-[#2B273C] bg-[#14121B] px-2 py-1">
                      <MessageSquare className="h-3 w-3 text-emerald-400" />
                      <span>
                        Captions {selectedVersion?.diff_summary?.captions_changed || 1}
                      </span>
                    </div>
                    <div className="flex items-center gap-1.5 rounded-lg border border-[#2B273C] bg-[#14121B] px-2 py-1">
                      <Volume2 className="h-3 w-3 text-pink-400" />
                      <span>Audio 1</span>
                    </div>
                    <div className="flex items-center gap-1.5 rounded-lg border border-[#2B273C] bg-[#14121B] px-2 py-1">
                      <PenTool className="h-3 w-3 text-indigo-400" />
                      <span>Masks 1</span>
                    </div>
                    <div className="col-span-3 flex items-center gap-1.5 rounded-lg border border-[#2B273C] bg-[#14121B] px-2 py-1">
                      <Folder className="h-3 w-3 text-blue-400" />
                      <span>Media 3</span>
                    </div>
                  </div>
                </div>

                {/* Bottom Action Buttons: Preview & Compare */}
                <div className="flex items-center gap-2 pt-3 border-t border-[#262235]">
                  <Button
                    size="sm"
                    disabled={!selectedVersion || !HISTORICAL_PREVIEW_AVAILABLE}
                    title={
                      HISTORICAL_PREVIEW_AVAILABLE
                        ? "Preview this version read-only"
                        : "Historical preview is not available yet"
                    }
                    onClick={() => handlePreview(selectedVersion?.commit_id || "")}
                    className="flex-1 h-9 bg-[#A78BFA] hover:bg-[#B4A0FB] text-[#1B1430] text-xs font-semibold rounded-xl flex items-center justify-center gap-1.5 shadow-sm shadow-[#A78BFA]/30 disabled:opacity-50"
                  >
                    <Play className="h-3.5 w-3.5 fill-white" />
                    Preview
                  </Button>
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={!selectedVersion}
                    onClick={() => setActiveTab("compare")}
                    className="flex-1 h-9 border-[#342F48] bg-[#221F2F] hover:bg-[#2A2638] text-gray-200 hover:text-white text-xs font-semibold rounded-xl flex items-center justify-center gap-1.5 disabled:opacity-50"
                  >
                    <RefreshCw className="h-3.5 w-3.5" />
                    Compare
                  </Button>
                </div>
              </div>
            </div>

            {/* Bottom Row: Version List Rows */}
            <div className="rounded-2xl border border-[#272336] bg-[#15131C] p-2 flex flex-col gap-1.5 flex-1 overflow-y-auto">
              {versionsList.length === 0 ? (
                <div className="flex flex-1 items-center justify-center text-xs text-gray-500 py-6">
                  No saved versions in this project yet.
                </div>
              ) : (
                versionsList.map((ver) => {
                  const isSelected = ver.commit_id === selectedCommitId;
                  const totalChanges =
                    (ver.diff_summary?.clips_added || 0) +
                    (ver.diff_summary?.clips_modified || 0) +
                    (ver.diff_summary?.tracks_changed || 0) +
                    (ver.diff_summary?.effects_changed || 0);

                  return (
                    <div
                      key={ver.commit_id}
                      onClick={() => setSelectedCommitId(ver.commit_id)}
                      className={`flex items-center justify-between rounded-xl p-2.5 cursor-pointer transition-colors ${
                        isSelected
                          ? "border border-[#A78BFA] bg-[#1E192D] shadow-sm shadow-[#A78BFA]/10"
                          : "border border-transparent hover:border-[#2D283E] hover:bg-[#1A1822]"
                      }`}
                    >
                      <div className="flex items-center gap-3">
                        <div className="h-10 w-10 rounded-lg border border-[#3A344E] bg-black/60 overflow-hidden flex items-center justify-center flex-shrink-0">
                          <Sparkles className="h-4 w-4 text-[#A78BFA]" />
                        </div>
                        <div>
                          <div className="flex items-center gap-2">
                            <span className="text-xs font-bold text-white">
                              {ver.message || `Version ${ver.sequence_number}`}
                            </span>
                            <span className="text-[11px] text-gray-400">
                              {new Date(ver.created_at).toLocaleString([], {
                                month: "short",
                                day: "numeric",
                                hour: "2-digit",
                                minute: "2-digit",
                              })}
                            </span>
                            <span className="text-gray-500">â€¢</span>
                            <span className="text-[11px] text-gray-300">
                              {ver.diff_summary?.descriptions?.[0] ||
                                "Incremental project snapshot."}
                            </span>
                          </div>
                        </div>
                      </div>

                      <div className="flex items-center gap-3">
                        <span className="flex items-center gap-1 rounded-full border border-[#A78BFA]/40 bg-[#A78BFA]/20 px-2.5 py-0.5 text-[11px] font-semibold text-[#C4B5FD]">
                          <GitBranch className="h-3 w-3" />
                          {branchesList.find((b) => b.id === ver.branch_id)?.name || "Main"}
                        </span>
                        <span className="text-xs text-gray-300 font-medium">
                          {totalChanges} changes
                        </span>
                        <button className="text-gray-400 hover:text-white p-1">
                          <MoreVertical className="h-4 w-4" />
                        </button>
                      </div>
                    </div>
                  );
                })
              )}
            </div>

            {/* Bottom Action Bar */}
            <div className="flex items-center justify-between pt-1 text-xs">
              <div className="flex items-center gap-2">
                <span className="text-gray-400 font-semibold mr-1">Actions:</span>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={!selectedVersion}
                  onClick={() => handleRestore(selectedVersion?.commit_id || "")}
                  className="h-8 border-[#2D283E] bg-[#1E1B28] text-xs font-semibold text-gray-300 hover:bg-[#282436] hover:text-white rounded-lg flex items-center gap-1.5 disabled:opacity-50"
                >
                  <RotateCcw className="h-3.5 w-3.5 text-gray-400" />
                  Revert
                </Button>

                <Button
                  variant="outline"
                  size="sm"
                  disabled={!selectedVersion}
                  onClick={() => {
                    showEditorNotice("Cherry-pick applies selected commit onto active branch.");
                  }}
                  className="h-8 border-[#2D283E] bg-[#1E1B28] text-xs font-semibold text-gray-300 hover:bg-[#282436] hover:text-white rounded-lg flex items-center gap-1.5 disabled:opacity-50"
                >
                  <GitBranch className="h-3.5 w-3.5 text-gray-400" />
                  Cherry-pick
                </Button>

                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => openOverlay("branch")}
                  className="h-8 border-[#2D283E] bg-[#1E1B28] text-xs font-semibold text-gray-300 hover:bg-[#282436] hover:text-white rounded-lg flex items-center gap-1.5"
                >
                  <GitBranch className="h-3.5 w-3.5 text-[#A78BFA]" />
                  Create Branch
                </Button>

                <Button
                  variant="outline"
                  size="sm"
                  disabled={!selectedVersion}
                  onClick={() => openOverlay("milestone")}
                  className="h-8 border-[#2D283E] bg-[#1E1B28] text-xs font-semibold text-gray-300 hover:bg-[#282436] hover:text-white rounded-lg flex items-center gap-1.5 disabled:opacity-50"
                >
                  <Bookmark className="h-3.5 w-3.5 text-amber-400" />
                  Create Milestone
                </Button>

                <Button
                  variant="outline"
                  size="sm"
                  disabled={!selectedVersion}
                  onClick={handleRollback}
                  className="h-8 border-[#2D283E] bg-[#1E1B28] text-xs font-semibold text-gray-300 hover:bg-[#282436] hover:text-white rounded-lg flex items-center gap-1.5 disabled:opacity-50"
                >
                  <RotateCcw className="h-3.5 w-3.5 text-gray-400" />
                  Rollback
                </Button>
              </div>

              {/* Red Trash Delete Button */}
              <button
                onClick={() => {
                  showEditorNotice("Branch deletion requires selecting an unreferenced branch.");
                }}
                className="h-8 w-8 rounded-lg border border-red-500/40 bg-red-500/10 hover:bg-red-500/20 text-red-400 flex items-center justify-center transition-colors"
                title="Delete"
              >
                <Trash2 className="h-4 w-4" />
              </button>
            </div>
          </div>
        )}

        {/* ========================================================================= */}
        {/* OTHER TABS: BRANCHES, COMPARE, MILESTONES                                  */}
        {/* ========================================================================= */}
        {activeTab === "compare" && (
          <div className="flex-1 overflow-hidden p-4">
            <HistoryCompareTab
              versions={versionsList}
              defaultTargetId={selectedCommitId}
              onRestore={handleRestore}
            />
          </div>
        )}

        {activeTab === "branches" && (
          <div className="flex-1 p-6 overflow-y-auto">
            <div className="flex items-center justify-between mb-4">
              <div>
                <h3 className="text-sm font-bold text-white">Project Branches</h3>
                <p className="text-xs text-gray-400">
                  Switch, merge or fork creative lines for your project
                </p>
              </div>
              <Button
                size="sm"
                onClick={() => openOverlay("branch")}
                className="bg-[#A78BFA] text-[#1B1430] hover:bg-[#B4A0FB] text-xs font-semibold"
              >
                <Plus className="h-3.5 w-3.5 mr-1.5" />
                New Branch
              </Button>
            </div>

            <div className="space-y-3">
              {branchesList.map((b) => (
                <div
                  key={b.id}
                  className="flex items-center justify-between p-4 rounded-xl border border-[#2D283E] bg-[#181622]"
                >
                  <div className="flex items-center gap-3">
                    <span
                      className="h-3 w-3 rounded-full"
                      style={{ backgroundColor: b.color }}
                    />
                    <div>
                      <div className="flex items-center gap-2">
                        <span className="text-sm font-bold text-white">{b.name}</span>
                        {b.id === vcsState?.current_branch.id && (
                          <span className="rounded-full bg-[#A78BFA]/20 text-[#C4B5FD] border border-[#A78BFA]/40 px-2 py-0.5 text-[10px] font-semibold">
                            ACTIVE HEAD
                          </span>
                        )}
                      </div>
                      <span className="text-xs text-gray-400">
                        {b.id === vcsState?.current_branch.id
                          ? "Current active branch timeline"
                          : `Branch identifier: ${b.id}`}
                      </span>
                    </div>
                  </div>
                  <div className="flex items-center gap-2">
                    {b.id !== vcsState?.current_branch.id ? (
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() => handleSwitchBranch(b.id)}
                        className="border-[#2D283E] bg-[#1E1B28] text-xs hover:bg-[#252234]"
                      >
                        Switch To Branch
                      </Button>
                    ) : (
                      <Button
                        variant="outline"
                        size="sm"
                        onClick={() => openOverlay("combine")}
                        className="border-[#2D283E] bg-[#1E1B28] text-xs"
                      >
                        <GitMerge className="h-3.5 w-3.5 mr-1.5 text-cyan-400" />
                        Combine Branches
                      </Button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </div>
        )}

        {activeTab === "milestones" && (
          <div className="flex-1 p-6 overflow-y-auto">
            <div className="flex items-center justify-between mb-4">
              <div>
                <h3 className="text-sm font-bold text-white">Project Milestones</h3>
                <p className="text-xs text-gray-400">
                  Protected named checkpoints preserved against garbage collection
                </p>
              </div>
              <Button
                size="sm"
                onClick={() => openOverlay("milestone")}
                className="bg-[#A78BFA] text-[#1B1430] hover:bg-[#B4A0FB] text-xs font-semibold"
              >
                <Plus className="h-3.5 w-3.5 mr-1.5" />
                Create Milestone
              </Button>
            </div>

            {milestonesList.length === 0 ? (
              <div className="rounded-xl border border-[#2D283E] bg-[#181622] p-8 text-center text-gray-400">
                <Bookmark className="h-8 w-8 text-amber-400/80 mx-auto mb-2" />
                <p className="text-sm font-semibold text-white">No milestones created yet</p>
                <p className="text-xs text-gray-500 mt-1">
                  Tag important milestones like client reviews and rough cuts to protect them from garbage collection.
                </p>
              </div>
            ) : (
              <div className="space-y-3">
                {milestonesList.map((m) => (
                  <div
                    key={m.name}
                    className="flex items-center justify-between p-4 rounded-xl border border-[#2D283E] bg-[#181622]"
                  >
                    <div className="flex items-center gap-3">
                      <Bookmark className="h-5 w-5 text-amber-400" />
                      <div>
                        <div className="flex items-center gap-2">
                          <span className="text-sm font-bold text-white">{m.name}</span>
                          <span className="rounded-full bg-amber-400/20 text-amber-300 border border-amber-400/40 px-2 py-0.5 text-[10px] font-semibold">
                            PROTECTED
                          </span>
                        </div>
                        <span className="text-xs text-gray-400">
                          Target commit: {m.commitId.slice(0, 8)} &bull; {new Date(m.date).toLocaleString()}
                        </span>
                      </div>
                    </div>
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => handleRestore(m.commitId)}
                      className="border-[#2D283E] bg-[#1E1B28] text-xs hover:bg-[#252234]"
                    >
                      Restore Checkpoint
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </div>
        )}

        {/* Milestone Prompt Dialog */}
        {milestonePromptOpen && (
          <div className="fixed inset-0 z-[650] pointer-events-auto flex items-center justify-center bg-black/80 backdrop-blur-sm">
            <div className="relative pointer-events-auto w-full max-w-sm rounded-2xl border border-[#2D283E] bg-[#161420] p-5 text-white shadow-2xl">
              <h3 className="text-sm font-bold text-white mb-1">Create Protected Milestone</h3>
              <p className="text-xs text-gray-400 mb-4">
                Tag selected version with a permanent named reference
              </p>
              <input
                type="text"
                value={milestoneName}
                onChange={(e) => setMilestoneName(e.target.value)}
                placeholder="e.g. client-review-1, final-delivery"
                autoFocus
                className="w-full rounded-xl border border-[#2D283E] bg-[#1C1A26] px-3 py-2 text-sm text-white mb-4 focus:border-[#A78BFA] focus:outline-none"
              />
              <div className="flex justify-end gap-2">
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => setMilestonePromptOpen(false)}
                  className="border-[#2D283E] bg-[#1C1A26] text-xs"
                >
                  Cancel
                </Button>
                <Button
                  size="sm"
                  onClick={handleCreateMilestone}
                  disabled={!milestoneName.trim()}
                  className="bg-[#A78BFA] text-[#1B1430] hover:bg-[#B4A0FB] text-xs font-semibold"
                >
                  Create
                </Button>
              </div>
            </div>
          </div>
        )}

        {/* Dialog Subcomponents */}
        <SaveVersionDialog
          open={saveDialogOpen}
          onClose={() => setSaveDialogOpen(false)}
          onSaved={refreshData}
        />

        <CreateBranchDialog
          open={createBranchOpen}
          onClose={() => setCreateBranchOpen(false)}
          fromCommitId={selectedCommitId}
          versions={versionsList}
          onBranchCreated={async () => {
            await refreshData();
          }}
        />

        <CombineDialog
          open={combineDialogOpen}
          onClose={() => setCombineDialogOpen(false)}
          onCombined={refreshData}
          currentBranch={vcsState?.current_branch}
        />
      </div>
    </div>
  );
}
