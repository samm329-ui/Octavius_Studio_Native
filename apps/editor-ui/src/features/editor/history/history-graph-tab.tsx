"use client";

import React, { useState } from "react";
import {
  GraphView,
  GraphNode,
  nativeVcsClient,
} from "../bridge/native-vcs-client";
import {
  GitCommit,
  GitBranch,
  Bookmark,
  Clock,
  ArrowRight,
  RotateCcw,
  Layers,
  Tag,
  Copy,
  Check,
  Plus,
  Download,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { showEditorNotice } from "../editor-notice";
import { hydrateFromNativeProject } from "../bridge/native-authority-hydrate";
import { exitHistoricalPreview, isHistoricalPreviewActive } from "./historical-preview";

interface HistoryGraphTabProps {
  graph: GraphView | null;
  activeBranchId?: string;
  onRestore: (commitId: string) => Promise<void>;
  onCompare: (commitId: string) => void;
  onRefresh: () => Promise<void>;
}

export default function HistoryGraphTab({
  graph,
  activeBranchId,
  onRestore,
  onCompare,
  onRefresh,
}: HistoryGraphTabProps) {
  const [selectedNode, setSelectedNode] = useState<GraphNode | null>(null);
  const [copied, setCopied] = useState<boolean>(false);
  const [milestonePrompt, setMilestonePrompt] = useState<boolean>(false);
  const [milestoneName, setMilestoneName] = useState<string>("");

  if (!graph || graph.nodes.length === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center p-8 text-center text-[#8A8A96]">
        <div className="flex h-12 w-12 items-center justify-center rounded-xl bg-white/5 text-[#A78BFA] mb-3">
          <GitBranch className="h-6 w-6" />
        </div>
        <p className="text-sm font-medium text-white">No versions saved yet</p>
        <p className="text-xs max-w-sm mt-1">
          Click &ldquo;Save Version&rdquo; in the top bar or press Ctrl+S to create your first permanent project milestone.
        </p>
      </div>
    );
  }

  // Node dimensions & layout constants
  const LANE_WIDTH = 56;
  const NODE_ROW_HEIGHT = 68;
  const START_X = 40;
  const START_Y = 40;

  // Map commit ID to coordinate
  const nodeCoords = new Map<string, { x: number; y: number }>();
  graph.nodes.forEach((node, index) => {
    const x = START_X + node.lane * LANE_WIDTH;
    const y = START_Y + index * NODE_ROW_HEIGHT;
    nodeCoords.set(node.commit_id, { x, y });
  });

  const totalHeight = Math.max(500, START_Y + graph.nodes.length * NODE_ROW_HEIGHT + 40);
  const maxLane = Math.max(...graph.nodes.map((n) => n.lane), 0);
  const totalWidth = Math.max(400, START_X + (maxLane + 1) * LANE_WIDTH + 80);

  const handleCopyId = (id: string) => {
    navigator.clipboard.writeText(id);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  const handleCreateMilestone = async () => {
    if (!selectedNode || !milestoneName.trim()) return;
    try {
      await nativeVcsClient.createMilestone({
        commitId: selectedNode.commit_id,
        name: milestoneName.trim(),
      });
      showEditorNotice(`Milestone "${milestoneName}" tagged.`);
      setMilestoneName("");
      setMilestonePrompt(false);
      await onRefresh();
    } catch (err) {
      showEditorNotice(`Failed to tag milestone: ${err instanceof Error ? err.message : err}`);
    }
  };

  const handleSwitchBranch = async (branchId: string, branchName: string) => {
    if (isHistoricalPreviewActive()) await exitHistoricalPreview();
    try {
      const restored = await nativeVcsClient.switchBranch(branchId);
      if (restored) {
        await hydrateFromNativeProject(restored);
        showEditorNotice(`Switched active version line to "${branchName}".`);
        await onRefresh();
      }
    } catch (err) {
      showEditorNotice(`Failed to switch version line: ${err instanceof Error ? err.message : err}`);
    }
  };

  const handleHistoricalExport = async (commitId: string) => {
    try {
      const job = await nativeVcsClient.historicalExport({
        commitId,
        outputPath: `export_vcs_${commitId.slice(0, 8)}.mp4`,
      });
      if (job) {
        showEditorNotice(`Queued isolated export for version (${commitId.slice(0, 8)}). Job: ${job}`);
      }
    } catch (err) {
      showEditorNotice(`Export failed: ${err instanceof Error ? err.message : err}`);
    }
  };

  const activeNode = selectedNode ?? graph.nodes.find((n) => n.is_head) ?? graph.nodes[0];

  return (
    <div className="flex h-full w-full">
      {/* Visual Canvas Area */}
      <div className="flex-1 overflow-auto p-6 bg-[#0E0E10] border-r border-[#2A2A32] relative select-none">
        <svg
          width={totalWidth}
          height={totalHeight}
          className="overflow-visible"
        >
          {/* Lane background guidelines */}
          {Array.from({ length: maxLane + 1 }).map((_, i) => (
            <line
              key={`lane-bg-${i}`}
              x1={START_X + i * LANE_WIDTH}
              y1={20}
              x2={START_X + i * LANE_WIDTH}
              y2={totalHeight - 20}
              stroke="rgba(255, 255, 255, 0.04)"
              strokeDasharray="4 4"
              strokeWidth={1}
            />
          ))}

          {/* Graph Edges */}
          {graph.edges.map((edge) => {
            const from = nodeCoords.get(edge.from_commit_id);
            const to = nodeCoords.get(edge.to_commit_id);
            if (!from || !to) return null;

            // Curving cubic bezier connection
            const midY = (from.y + to.y) / 2;
            const pathD = `M ${from.x} ${from.y} C ${from.x} ${midY}, ${to.x} ${midY}, ${to.x} ${to.y}`;

            return (
              <path
                key={`edge-${edge.from_commit_id}-${edge.to_commit_id}`}
                d={pathD}
                fill="none"
                stroke={edge.is_merge ? "#4ECDC4" : "#A78BFA"}
                strokeWidth={edge.is_merge ? 2.5 : 2}
                strokeOpacity={edge.is_merge ? 0.9 : 0.6}
                strokeDasharray={edge.is_merge ? "5 3" : undefined}
              />
            );
          })}

          {/* Graph Nodes */}
          {graph.nodes.map((node) => {
            const coord = nodeCoords.get(node.commit_id);
            if (!coord) return null;

            const isSelected = activeNode?.commit_id === node.commit_id;
            const nodeColor = node.branch_color || "#A78BFA";

            return (
              <g
                key={`node-${node.commit_id}`}
                onClick={() => setSelectedNode(node)}
                className="cursor-pointer group"
              >
                {/* Active HEAD pulse ring */}
                {node.is_head && (
                  <circle
                    cx={coord.x}
                    cy={coord.y}
                    r={16}
                    fill="none"
                    stroke={nodeColor}
                    strokeWidth={1.5}
                    strokeOpacity={0.4}
                    className="animate-ping origin-center"
                    style={{ transformOrigin: `${coord.x}px ${coord.y}px` }}
                  />
                )}

                {/* Selection Ring */}
                {isSelected && (
                  <circle
                    cx={coord.x}
                    cy={coord.y}
                    r={14}
                    fill="none"
                    stroke="#FFFFFF"
                    strokeWidth={2}
                  />
                )}

                {/* Main Node Circle */}
                <circle
                  cx={coord.x}
                  cy={coord.y}
                  r={10}
                  fill={node.is_head ? nodeColor : "#141418"}
                  stroke={nodeColor}
                  strokeWidth={2.5}
                  className="transition-transform duration-150 group-hover:scale-125"
                  style={{ transformOrigin: `${coord.x}px ${coord.y}px` }}
                />

                {/* Inner dot for non-head nodes */}
                {!node.is_head && (
                  <circle
                    cx={coord.x}
                    cy={coord.y}
                    r={3.5}
                    fill={nodeColor}
                  />
                )}

                {/* Node Metadata Text */}
                <text
                  x={coord.x + 22}
                  y={coord.y - 4}
                  fill={isSelected ? "#FFFFFF" : "#D0D0DC"}
                  fontSize={13}
                  fontWeight={isSelected || node.is_head ? "600" : "500"}
                  className="font-sans"
                >
                  {node.message || `Version ${node.sequence_number}`}
                </text>

                {/* Sequence tag + Relative time */}
                <text
                  x={coord.x + 22}
                  y={coord.y + 14}
                  fill="#757582"
                  fontSize={11}
                  className="font-sans"
                >
                  v{node.sequence_number} &bull; {new Date(node.created_at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })} &bull; {node.branch_name}
                </text>

                {/* Milestone Badge Pill */}
                {node.milestones && node.milestones.length > 0 && (
                  <g transform={`translate(${coord.x + 22 + (node.message?.length || 10) * 8 + 30}, ${coord.y - 14})`}>
                    <rect
                      width={node.milestones[0].length * 7 + 22}
                      height={18}
                      rx={9}
                      fill="#FFD166"
                      fillOpacity={0.15}
                      stroke="#FFD166"
                      strokeWidth={1}
                      strokeOpacity={0.5}
                    />
                    <text
                      x={11}
                      y={13}
                      fill="#FFD166"
                      fontSize={10}
                      fontWeight="600"
                    >
                      {node.milestones[0]}
                    </text>
                  </g>
                )}
              </g>
            );
          })}
        </svg>
      </div>

      {/* Inspector Sidebar */}
      <div className="w-[380px] bg-[#111115] p-6 flex flex-col justify-between overflow-y-auto">
        {activeNode ? (
          <div className="space-y-6">
            {/* Header info */}
            <div>
              <div className="flex items-center justify-between">
                <span
                  className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-xs font-semibold"
                  style={{
                    backgroundColor: `${activeNode.branch_color || "#A78BFA"}20`,
                    color: activeNode.branch_color || "#A78BFA",
                    border: `1px solid ${activeNode.branch_color || "#A78BFA"}40`,
                  }}
                >
                  <GitBranch className="h-3 w-3" />
                  {activeNode.branch_name} &bull; v{activeNode.sequence_number}
                </span>

                {activeNode.is_head && (
                  <span className="text-[11px] font-semibold uppercase tracking-wider text-[#4ECDC4] bg-[#4ECDC4]/10 px-2 py-0.5 rounded border border-[#4ECDC4]/20">
                    Active HEAD
                  </span>
                )}
              </div>

              <h3 className="text-base font-semibold text-white mt-3">
                {activeNode.message || `Version ${activeNode.sequence_number}`}
              </h3>

              <div className="flex items-center gap-2 mt-1 text-xs text-[#8A8A96]">
                <Clock className="h-3.5 w-3.5" />
                <span>{new Date(activeNode.created_at).toLocaleString()}</span>
              </div>
            </div>

            {/* Commit ID */}
            <div className="rounded-lg border border-[#25252D] bg-[#17171D] p-3">
              <div className="flex items-center justify-between text-xs text-[#8A8A96] mb-1">
                <span>Commit ID</span>
                <button
                  onClick={() => handleCopyId(activeNode.commit_id)}
                  className="flex items-center gap-1 text-[#A78BFA] hover:underline"
                >
                  {copied ? <Check className="h-3 w-3" /> : <Copy className="h-3 w-3" />}
                  {copied ? "Copied" : "Copy"}
                </button>
              </div>
              <div className="font-mono text-xs text-white truncate">
                {activeNode.commit_id}
              </div>
            </div>

            {/* Diff Summary Badges */}
            <div className="space-y-2">
              <span className="text-xs font-medium text-[#8A8A96] uppercase tracking-wider">
                Changes in this version
              </span>
              <div className="flex flex-wrap gap-2 pt-1">
                {activeNode.diff_summary.clips_added > 0 && (
                  <span className="px-2.5 py-1 rounded-md bg-emerald-500/10 text-emerald-400 border border-emerald-500/20 text-xs font-medium">
                    +{activeNode.diff_summary.clips_added} clips added
                  </span>
                )}
                {activeNode.diff_summary.clips_removed > 0 && (
                  <span className="px-2.5 py-1 rounded-md bg-rose-500/10 text-rose-400 border border-rose-500/20 text-xs font-medium">
                    -{activeNode.diff_summary.clips_removed} clips removed
                  </span>
                )}
                {activeNode.diff_summary.clips_modified > 0 && (
                  <span className="px-2.5 py-1 rounded-md bg-amber-500/10 text-amber-400 border border-amber-500/20 text-xs font-medium">
                    ~{activeNode.diff_summary.clips_modified} clips edited
                  </span>
                )}
                {activeNode.diff_summary.tracks_changed > 0 && (
                  <span className="px-2.5 py-1 rounded-md bg-blue-500/10 text-blue-400 border border-blue-500/20 text-xs font-medium">
                    {activeNode.diff_summary.tracks_changed} tracks modified
                  </span>
                )}
                {activeNode.diff_summary.clips_added === 0 &&
                  activeNode.diff_summary.clips_removed === 0 &&
                  activeNode.diff_summary.clips_modified === 0 && (
                    <span className="text-xs text-[#757582]">
                      Initial project state or metadata change
                    </span>
                  )}
              </div>
            </div>

            {/* Milestones */}
            <div className="space-y-2">
              <div className="flex items-center justify-between">
                <span className="text-xs font-medium text-[#8A8A96] uppercase tracking-wider">
                  Milestones
                </span>
                <button
                  onClick={() => setMilestonePrompt(true)}
                  className="flex items-center gap-1 text-xs text-[#A78BFA] hover:underline"
                >
                  <Plus className="h-3 w-3" />
                  Tag Milestone
                </button>
              </div>

              {milestonePrompt && (
                <div className="flex items-center gap-2 p-2 rounded-lg bg-[#17171D] border border-[#25252D]">
                  <input
                    type="text"
                    placeholder="Milestone tag (e.g. Rough Cut v1)"
                    value={milestoneName}
                    onChange={(e) => setMilestoneName(e.target.value)}
                    className="flex-1 bg-transparent text-xs text-white outline-none"
                    autoFocus
                  />
                  <Button
                    size="sm"
                    onClick={handleCreateMilestone}
                    className="h-6 px-2 text-[11px] bg-[#A78BFA] hover:bg-[#B4A0FB] text-[#1B1430] font-semibold"
                  >
                    Save
                  </Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => setMilestonePrompt(false)}
                    className="h-6 px-2 text-[11px]"
                  >
                    Cancel
                  </Button>
                </div>
              )}

              {activeNode.milestones && activeNode.milestones.length > 0 ? (
                <div className="flex flex-wrap gap-2">
                  {activeNode.milestones.map((m) => (
                    <span
                      key={m}
                      className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-xs font-medium bg-[#FFD166]/15 text-[#FFD166] border border-[#FFD166]/30"
                    >
                      <Bookmark className="h-3 w-3" />
                      {m}
                    </span>
                  ))}
                </div>
              ) : (
                <p className="text-xs text-[#757582]">No milestone tags on this version</p>
              )}
            </div>

            {/* Action Buttons */}
            <div className="pt-4 border-t border-[#25252D] space-y-2.5">
              {activeNode.branch_id !== (activeBranchId || graph?.active_branch_id) && (
                <Button
                  onClick={() => handleSwitchBranch(activeNode.branch_id, activeNode.branch_name)}
                  className="w-full justify-center bg-[#4ECDC4] hover:bg-[#3db8af] text-[#0E0E10] text-xs h-9 font-semibold"
                >
                  <GitBranch className="h-3.5 w-3.5 mr-2" />
                  Switch to {activeNode.branch_name}
                </Button>
              )}

              <Button
                onClick={() => onRestore(activeNode.commit_id)}
                className="w-full justify-center bg-[#A78BFA] hover:bg-[#B4A0FB] text-[#1B1430] text-xs h-9 font-semibold"
              >
                <RotateCcw className="h-3.5 w-3.5 mr-2" />
                Restore this Version
              </Button>

              <Button
                variant="outline"
                onClick={() => handleHistoricalExport(activeNode.commit_id)}
                className="w-full justify-center border-[#2A2A32] bg-[#1A1A22] hover:bg-[#252530] text-[#E0E0E6] text-xs h-9"
              >
                <Download className="h-3.5 w-3.5 mr-2" />
                Export this Version
              </Button>

              <Button
                variant="outline"
                onClick={() => onCompare(activeNode.commit_id)}
                className="w-full justify-center border-[#2A2A32] bg-[#1A1A22] hover:bg-[#252530] text-[#E0E0E6] text-xs h-9"
              >
                <Layers className="h-3.5 w-3.5 mr-2" />
                Compare with Current
              </Button>
            </div>
          </div>
        ) : (
          <div className="text-xs text-[#757582] text-center my-auto">
            Select a version node in the graph to inspect its details and actions.
          </div>
        )}
      </div>
    </div>
  );
}
