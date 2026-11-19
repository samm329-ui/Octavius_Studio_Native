/**
 * bridge/native-vcs-client.ts
 *
 * TypeScript client for the native Octavius Version Control System (VCS)
 * and crash-recovery infrastructure.
 */

import { invokeNative, listenNativeEvent } from "./native-event-bridge";

// Setup event bridge between Tauri native shell and web DOM
if (typeof window !== "undefined") {
  listenNativeEvent("octavius://vcs-changed", () => {
    window.dispatchEvent(new CustomEvent("octavius-vcs-changed"));
  });
}

function notifyVcsChanged() {
  if (typeof window !== "undefined") {
    window.dispatchEvent(new CustomEvent("octavius-vcs-changed"));
  }
}

export interface BranchRef {
  id: string;
  name: string;
  color: string;
  head_commit_id: string | null;
  created_from_commit_id: string | null;
  created_at: number;
  updated_at: number;
  archived: boolean;
}

export interface DiffSummary {
  clips_added: number;
  clips_removed: number;
  clips_modified: number;
  tracks_changed: number;
  effects_changed: number;
  transitions_changed: number;
  captions_changed?: number;
  keyframes_changed?: number;
  descriptions: string[];
}

export interface CommitSummary {
  commit_id: string;
  created_at: number;
  message: string | null;
  sequence_number: number;
  branch_id: string;
  parent_ids: string[];
  diff_summary: DiffSummary;
}

export interface GraphNode {
  commit_id: string;
  parent_ids: string[];
  branch_id: string;
  branch_name: string;
  branch_color: string;
  sequence_number: number;
  message: string | null;
  created_at: number;
  lane: number;
  is_head: boolean;
  is_current_branch: boolean;
  milestones: string[];
  diff_summary: DiffSummary;
}

export interface GraphEdge {
  from_commit_id: string;
  to_commit_id: string;
  is_merge: boolean;
}

export interface GraphView {
  nodes: GraphNode[];
  edges: GraphEdge[];
  active_branch_id: string;
  active_commit_id: string | null;
}

export interface ClipChangeDetail {
  kind: string;
  detail: Record<string, unknown>;
}

export interface ClipDiffItem {
  clip_id: string;
  clip_name: string;
  track_id: string;
  change_type: "added" | "deleted" | "modified";
  changes: ClipChangeDetail[];
  before?: Record<string, unknown> | null;
  after?: Record<string, unknown> | null;
}

export interface TrackDiffItem {
  track_id: string;
  track_name: string;
  change_type: "added" | "deleted" | "modified";
  modified_properties: string[];
}

export interface TransitionDiffItem {
  transition_id: string;
  transition_kind: string;
  change_type: "added" | "deleted" | "modified";
  incoming_clip_id: string | null;
  outgoing_clip_id: string | null;
}

export interface MarkerDiffItem {
  marker_id: string;
  label: string;
  change_type: "added" | "deleted" | "modified";
  time_ms: number;
}

export interface CaptionDiffItem {
  caption_id: string;
  change_type: "added" | "deleted" | "modified";
  text_before: string | null;
  text_after: string | null;
  time_before: [number, number] | null;
  time_after: [number, number] | null;
}

export interface KeyframeDiffItem {
  clip_id: string;
  property: string;
  change_type: "added" | "deleted" | "modified";
  keyframes_before_count: number;
  keyframes_after_count: number;
  summary: string;
}

export interface DependencyDiffItem {
  source_entity: string;
  target_entity: string;
  relationship: string;
  status: "resolved" | "broken_missing_target";
}

export interface SemanticDiffReport {
  summary: DiffSummary;
  clip_diffs: ClipDiffItem[];
  track_diffs: TrackDiffItem[];
  transition_diffs: TransitionDiffItem[];
  marker_diffs: MarkerDiffItem[];
  caption_diffs: CaptionDiffItem[];
  keyframe_diffs: KeyframeDiffItem[];
  dependency_diffs: DependencyDiffItem[];
  project_name_changed: [string, string] | null;
  media_assets_added: string[];
  media_assets_removed: string[];
  grading_modified: boolean;
  raw_json_differences?: string[] | null;
}

export interface MilestoneRef {
  id: string;
  name: string;
  commit_id: string;
  created_at: number;
  protected: boolean;
  description: string | null;
}

export interface MergeConflict {
  conflict_id: string;
  entity_type: string;
  entity_id: string;
  description: string;
  detail: Record<string, unknown>;
  base_value?: unknown;
  our_value?: unknown;
  their_value?: unknown;
}

export type CombineResponse =
  | { type: "Success"; commit_id: string; project: Record<string, unknown> }
  | { type: "Conflict"; conflicts: MergeConflict[]; partial_project: Record<string, unknown> };

export interface VcsStateReport {
  current_branch: BranchRef;
  head_commit: CommitSummary | null;
  is_dirty: boolean;
  current_revision: number;
  saved_revision: number;
  project_path: string | null;
}

export interface SaveVersionResponse {
  commit_id: string;
  is_new: boolean;
  summary: CommitSummary;
}

export interface RecoveryCandidate {
  sessionId: string;
  path: string;
  projectId: string;
  projectName: string;
  projectPath: string | null;
  updatedUnixMs: number;
  revision: number;
}

export interface HistoricalPreviewBinding {
  version: number;
  context_kind: number;
  context_id: number;
  generation: number;
  revision: number;
  timebase_num: number;
  timebase_den: number;
}

export interface HistoricalPreviewFrameAck {
  context_id: number;
  generation: number;
  revision: number;
  frame_index: number;
  streamed: boolean;
}

export class NativeVcsClient {
  async getCurrentState(): Promise<VcsStateReport | null> {
    const res = invokeNative<VcsStateReport>("octavius_vcs_current_state");
    return res ? await res : null;
  }

  async saveVersion(params: {
    message?: string;
    description?: string;
    thumbnailBase64?: string;
  }): Promise<SaveVersionResponse | null> {
    const res = invokeNative<SaveVersionResponse>("octavius_vcs_save_version", {
      message: params.message ?? null,
      description: params.description ?? null,
      thumbnailBase64: params.thumbnailBase64 ?? null,
    });
    const result = res ? await res : null;
    if (result) notifyVcsChanged();
    return result;
  }

  async getGraph(): Promise<GraphView | null> {
    const res = invokeNative<GraphView>("octavius_vcs_get_graph");
    return res ? await res : null;
  }

  async listVersions(): Promise<CommitSummary[] | null> {
    const res = invokeNative<CommitSummary[]>("octavius_vcs_list_versions");
    return res ? await res : null;
  }

  async compareVersions(
    baseCommitId: string | null | undefined,
    targetCommitId: string
  ): Promise<SemanticDiffReport | null> {
    const res = invokeNative<SemanticDiffReport>("octavius_vcs_compare_versions", {
      baseCommitId: baseCommitId ?? null,
      targetCommitId,
    });
    return res ? await res : null;
  }

  async switchBranch(targetBranchId: string): Promise<Record<string, unknown> | null> {
    const res = invokeNative<Record<string, unknown> | null>("octavius_vcs_switch_branch", {
      targetBranchId,
    });
    const result = res ? await res : null;
    if (result) notifyVcsChanged();
    return result;
  }

  async createBranch(
    name: string,
    fromCommitId?: string,
    color?: string
  ): Promise<BranchRef | null> {
    const res = invokeNative<BranchRef>("octavius_vcs_create_branch", {
      name,
      fromCommitId: fromCommitId ?? null,
      color: color ?? null,
    });
    const result = res ? await res : null;
    if (result) notifyVcsChanged();
    return result;
  }

  async restoreVersion(
    commitId: string,
    createNewVersion: boolean = true
  ): Promise<Record<string, unknown> | null> {
    const res = invokeNative<Record<string, unknown>>("octavius_vcs_restore_version", {
      commitId,
      createNewVersion,
    });
    const result = res ? await res : null;
    if (result) notifyVcsChanged();
    return result;
  }

  async previewVersion(commitId: string): Promise<Record<string, unknown> | null> {
    const res = invokeNative<Record<string, unknown>>("octavius_vcs_preview_version", {
      commitId,
    });
    return res ? await res : null;
  }

  async beginHistoricalPreview(
    project: Record<string, unknown>,
    commitId: string,
  ): Promise<HistoricalPreviewBinding | null> {
    const res = invokeNative<HistoricalPreviewBinding>("octavius_vcs_preview_begin", {
      project,
      commitId,
    });
    return res ? await res : null;
  }

  async historicalPreviewFrame(
    timeMs: number,
    width: number = 0,
    height: number = 0,
  ): Promise<HistoricalPreviewFrameAck | null> {
    const res = invokeNative<HistoricalPreviewFrameAck>("octavius_vcs_preview_frame", {
      timeMs,
      width,
      height,
    });
    return res ? await res : null;
  }

  async endHistoricalPreview(): Promise<boolean> {
    const res = invokeNative<boolean>("octavius_vcs_preview_end", {});
    return (await res) === true;
  }

  async historicalExport(params: {
    commitId: string;
    outputPath: string;
    assetDir?: string;
    fps?: number;
    width?: number;
    height?: number;
    container?: string;
    codec?: string;
    audioCodec?: string;
    quality?: string;
  }): Promise<string | null> {
    const res = invokeNative<string>("octavius_vcs_historical_export", {
      commitId: params.commitId,
      outputPath: params.outputPath,
      assetDir: params.assetDir ?? "",
      fps: params.fps ?? 30,
      width: params.width ?? 1920,
      height: params.height ?? 1080,
      container: params.container ?? null,
      codec: params.codec ?? null,
      audioCodec: params.audioCodec ?? null,
      quality: params.quality ?? null,
    });
    return res ? await res : null;
  }

  async combineBranches(
    sourceCommitId: string,
    resolutions?: Record<string, "ours" | "theirs">,
    expectedHeadCommitId?: string
  ): Promise<CombineResponse | null> {
    const res = invokeNative<CombineResponse>("octavius_vcs_combine_branches", {
      sourceCommitId,
      resolutions: resolutions ? { choices: resolutions } : null,
      expectedHeadCommitId: expectedHeadCommitId ?? null,
    });
    const result = res ? await res : null;
    if (result) notifyVcsChanged();
    return result;
  }

  async createMilestone(params: {
    commitId: string;
    name: string;
    description?: string;
    color?: string;
    isProtected?: boolean;
  }): Promise<MilestoneRef | null> {
    const res = invokeNative<MilestoneRef>("octavius_vcs_create_milestone", {
      commitId: params.commitId,
      name: params.name,
      description: params.description ?? null,
      color: params.color ?? null,
      isProtected: params.isProtected ?? false,
    });
    const result = res ? await res : null;
    if (result) notifyVcsChanged();
    return result;
  }

  async deleteMilestone(milestoneId: string): Promise<boolean> {
    const res = invokeNative<void>("octavius_vcs_delete_milestone", { milestoneId });
    if (!res) return false;
    await res;
    notifyVcsChanged();
    return true;
  }

  async rollbackBranch(
    branchId: string,
    targetCommitId: string
  ): Promise<Record<string, unknown> | null> {
    const res = invokeNative<Record<string, unknown>>("octavius_vcs_rollback_branch", {
      branchId,
      targetCommitId,
    });
    const result = res ? await res : null;
    if (result) notifyVcsChanged();
    return result;
  }

  async scanRecovery(): Promise<RecoveryCandidate[]> {
    const res = invokeNative<RecoveryCandidate[]>("octavius_vcs_scan_recovery");
    return res ? (await res) ?? [] : [];
  }

  async recoverCandidate(candidatePath: string): Promise<Record<string, unknown> | null> {
    const res = invokeNative<Record<string, unknown>>("octavius_vcs_recover_candidate", {
      candidatePath,
    });
    const result = res ? await res : null;
    if (result) notifyVcsChanged();
    return result;
  }

  async discardCandidate(candidatePath: string): Promise<boolean> {
    const res = invokeNative<boolean>("octavius_vcs_discard_recovery_candidate", {
      candidatePath,
    });
    return res ? (await res) ?? false : false;
  }

  async triggerRecoverySnapshot(): Promise<boolean> {
    const res = invokeNative<boolean>("octavius_vcs_trigger_recovery_snapshot");
    return res ? (await res) ?? false : false;
  }
}

export const nativeVcsClient = new NativeVcsClient();
