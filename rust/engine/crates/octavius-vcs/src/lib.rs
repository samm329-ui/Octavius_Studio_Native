//! Octavius Version Control System (VCS) Engine.
//!
//! Provides native, production-grade content-addressed project snapshots, DAG topology,
//! branch lines, semantic timeline diffing, three-way combine (merge), milestones,
//! transaction safety, and maintenance.

pub mod adapter;
pub mod canonical;
pub mod dag;
pub mod dag_index;
pub mod diff;
pub mod maintenance;
pub mod merge;
pub mod objects;
pub mod objects_chunked;
pub mod operations;
pub mod relationships;
pub mod migration;
pub mod repository;
pub mod schema;
pub mod transaction;

pub use adapter::{
    create_core_subsystem_registry, AdapterError, CapabilitySet, CapabilityTier, Change,
    ChangeKind, AudioAdapter, CaptionAdapter, ClipAdapter, ClipTransformAdapter, ColorGradingAdapter,
    FontAdapter, MediaAdapter, MarkerAdapter, LibraryAdapter,
    Dependency, DependencyKind, EffectAdapter, KeyframeAdapter, MaskAdapter, MergeOutcome,
    ProjectAdapter, RegistryError, RestoreMutation, RestorePlan, SequenceAdapter, SubsystemAdapter,
    SubsystemCoverageEntry, SubsystemCoverageReport, SubsystemCoverageStatus, SubsystemId,
    SubsystemRegistry, SubsystemState, TextAdapter, TrackAdapter, TransitionAdapter, Violation,
    ViolationSeverity,
};

pub use canonical::{canonicalize_project, sha256_hex, strip_transient_ui_state};
pub use dag_index::{load_dag_index, rebuild_dag_index, CommitDagIndex, DagIndexEntry};
pub use dag::{all_ancestors, find_merge_base, generate_graph_view, GraphEdge, GraphNode, GraphView};
pub use diff::{
    diff_projects, ChangeType, ClipChangeDetail, ClipDiffItem, MarkerDiffItem, SemanticDiffReport,
    TrackDiffItem, TransitionDiffItem,
};
pub use maintenance::{GcReport, IntegrityReport, VcsMaintenance};
pub use relationships::{
    extract_project_edges, validate_project_relationships, EdgeKind, RelationshipEdge,
    RelationshipValidationError,
};
pub use merge::{
    resolve_merge_conflicts, three_way_merge, ConflictResolutionMap, MergeConflict,
    MergeResult, ResolutionChoice,
};
pub use migration::{migrate_v1_to_v2, MigrationReport};
pub use objects::{
    compress_payload, decompress_payload, BranchRef, CommitObject, CommitSummary, CompressionCodec,
    DiffSummary, MilestoneRef, ReflogEntry, SnapshotObject, FORMAT_COMMIT, FORMAT_SNAPSHOT,
};
pub use operations::{
    build_render_manifest, manifest_to_json, verify_render_manifest, CombineResult,
    DeltaResult, ManifestVerificationReport, RenderManifest, RenderManifestEntry,
    SaveVersionResult, VcsOperations, EXPORT_SNAPSHOT_ABI, MASK_SEGMENTATION_MODEL,
};
pub use repository::{
    Repository, DEFAULT_BRANCH_COLOR, DEFAULT_BRANCH_NAME, HEAD_FILE, REPO_META_FILE, VCS_DIR,
};
pub use transaction::{
    PublicationStage, TransactionManager, TransactionRecord, TransactionStatus, TransactionType,
};

/// Derives the publication stage for diagnostics from durable evidence ONLY.
/// The event-folded `publication_stage` is an Ord-max of breadcrumbs journaled
/// *before* the write, so it must never be presented as publication state to
/// callers. Any missing/inconsistent evidence reads as NotStarted (fail honest,
/// not fail confident).
fn publication_stage_from_evidence(root: &std::path::Path, txn_id: &str) -> PublicationStage {
    use crate::transaction::{
        classify_refs_publication, read_before_evidence, read_prepared_payload,
        RefsPublicationClassification,
    };

    let before = match read_before_evidence(root, txn_id) {
        Ok(b) => b,
        Err(_) => return PublicationStage::NotStarted,
    };
    let prepared = match read_prepared_payload(root, txn_id) {
        Ok(p) => p,
        Err(_) => return PublicationStage::NotStarted,
    };
    let manifest = match crate::repository::refs_manifest::RefsManifest::load(root) {
        Ok(m) => m,
        Err(_) => return PublicationStage::NotStarted,
    };
    match classify_refs_publication(before.as_ref(), prepared.as_ref(), &manifest) {
        Ok(RefsPublicationClassification::Published) => PublicationStage::RefsPublished,
        _ => PublicationStage::NotStarted,
    }
}

/// Summary of a non-terminal transaction blocking mutations until resolved/abandoned.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlockingTransactionSummary {
    pub txn_id: String,
    pub operation: TransactionType,
    pub status: TransactionStatus,
    pub publication_stage: PublicationStage,
    pub refs_generation_before: u64,
    pub compensation_started: bool,
    pub compensation_completed: bool,
}

use octavius_core::model::Project;
use std::io;
use std::path::Path;

/// Unified high-level VCS Engine facade for desktop application and Tauri bridge.
#[derive(Debug, Clone)]
pub struct VcsEngine {
    pub repo: Repository,
}

impl VcsEngine {
    /// Opens or initializes a VCS repository for the given project directory and ID.
    ///
    /// Any interrupted transaction must be fully reconciled before the repository
    /// is exposed. A recovery failure is fatal at the open seam: the caller learns
    /// exactly which transaction blocked the open (the diagnostic preserved from
    /// the H-2 fail-closed scan identifies the file and reason). The repository
    /// is never silently exposed in a partially reconciled state.
    pub fn open_or_init(project_dir: &Path, project_id: &str) -> io::Result<Self> {
        let repo = Repository::open_or_init(project_dir, project_id)?;
        // Recover any interrupted transactions from previous session. Fail-closed:
        // if recovery cannot safely complete, the repository is NOT exposed.
        TransactionManager::recover_interrupted_transactions(&repo).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!(
                    "Repository recovery failed during VcsEngine::open_or_init: {e}. \
                     Refusing to open; inspect or repair the transactions directory first; \
                     no repository state was modified by this call path."
                ),
            )
        })?;
        Ok(Self { repo })
    }

    /// Loads and hydrates the authoritative active project for the editor shell,
    /// timeline editing initialization, render/export, and playback.
    /// Fails closed if any transaction is in Conflict or RecoveryRequired state (§10.8, §15.12).
    pub fn load_active_project(&self) -> io::Result<Project> {
        TransactionManager::check_recovery_required(&self.repo.root)?;
        let active_branch = self.repo.get_head_branch()?;
        if let Some(head_commit_id) = &active_branch.head_commit_id {
            let commit = self.repo.read_commit(head_commit_id)?;
            let snapshot = self.repo.read_snapshot(&commit.snapshot_id)?;
            snapshot.decode_project()
        } else {
            let working_path = self.repo.project_dir.join(format!("{}.octavius", self.repo.meta.project_id));
            if working_path.exists() {
                let bytes = std::fs::read(&working_path)?;
                let file = octavius_format::decode(&bytes)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                Ok(file.project)
            } else {
                Ok(octavius_core::model::create_empty_project(&self.repo.meta.project_id))
            }
        }
    }

    /// Saves the current project state as a permanent version on the active branch line.
    pub fn save_version(
        &self,
        project: &Project,
        message: Option<String>,
        author: Option<String>,
        thumbnail_bytes: Option<&[u8]>,
    ) -> io::Result<SaveVersionResult> {
        VcsOperations::save_version(&self.repo, project, message, author, thumbnail_bytes)
    }

    /// Saves a version after applying mutations through the candidate-project rule (§B).
    pub fn save_candidate_version(
        &self,
        active_project: &Project,
        mutations: &[(SubsystemId, SubsystemState)],
        message: Option<String>,
        author: Option<String>,
        thumbnail_bytes: Option<&[u8]>,
    ) -> io::Result<(SaveVersionResult, Project)> {
        let registry = adapter::create_core_subsystem_registry();
        let candidate = registry
            .write_candidate(active_project, mutations)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let res = self.save_version(&candidate, message, author, thumbnail_bytes)?;
        Ok((res, candidate))
    }

    /// Retrieves complete DAG graph view for UI rendering.
    pub fn get_graph_view(&self) -> io::Result<GraphView> {
        generate_graph_view(&self.repo)
    }

    /// Lists all commits on the active branch line in topological chronological order.
    pub fn list_versions(&self) -> io::Result<Vec<CommitSummary>> {
        let active_branch = self.repo.get_head_branch()?;
        let head_id = active_branch.head_commit_id;
        let mut summaries = Vec::new();

        let mut curr_opt = head_id;
        while let Some(curr_id) = curr_opt {
            let commit = self.repo.read_commit(&curr_id)?;
            let summary = match self.repo.read_summary(&curr_id) {
                Ok(s) => s,
                Err(e) if e.kind() == io::ErrorKind::NotFound => CommitSummary {
                    commit_id: commit.id.clone(),
                    created_at: commit.created_at,
                    message: commit.message.clone(),
                    sequence_number: commit.sequence_number,
                    branch_id: commit.branch_id.clone(),
                    parent_ids: commit.parents.clone(),
                    diff_summary: DiffSummary::default(),
                },
                Err(e) => return Err(e),
            };
            summaries.push(summary);
            curr_opt = commit.parents.first().cloned();
        }

        Ok(summaries)
    }

    /// Loads (or rebuilds) the derived commit DAG index used for fast ancestor
    /// queries and history pagination. Always validated against refs.
    pub fn dag_index(&self) -> io::Result<crate::dag_index::CommitDagIndex> {
        crate::dag_index::load_dag_index(&self.repo)
    }

    /// Paginated first-parent history from `anchor` (defaults to branch HEAD), newest first.
    pub fn history_page(
        &self,
        anchor: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> io::Result<Vec<crate::dag_index::DagIndexEntry>> {
        let index = crate::dag_index::load_dag_index(&self.repo)?;
        let anchor = match anchor {
            Some(a) => a.to_string(),
            None => self.repo.get_head_branch()?.head_commit_id.ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "branch has no versions yet")
            })?,
        };
        Ok(index.history_page(&anchor, offset, limit))
    }

    /// Compares two versions or current project against a version.
    pub fn compare_versions(
        &self,
        base_commit_id: &str,
        target_commit_id: &str,
    ) -> io::Result<SemanticDiffReport> {
        let base_commit = self.repo.read_commit(base_commit_id)?;
        let target_commit = self.repo.read_commit(target_commit_id)?;

        let base_proj = self
            .repo
            .read_snapshot(&base_commit.snapshot_id)?
            .decode_project()?;

        let target_proj = self
            .repo
            .read_snapshot(&target_commit.snapshot_id)?
            .decode_project()?;

        Ok(diff_projects(&base_proj, &target_proj))
    }

    /// Switches the active branch line, returning the restored project state for hydration.
    pub fn switch_branch(&self, target_branch_id: &str) -> io::Result<Option<Project>> {
        VcsOperations::switch_branch(&self.repo, target_branch_id)
    }

    /// Creates a new branch line.
    pub fn create_branch(
        &self,
        name: &str,
        from_commit_id: Option<String>,
        color: Option<String>,
    ) -> io::Result<BranchRef> {
        VcsOperations::create_branch(&self.repo, name, from_commit_id, color)
    }

    /// Restores project state from a previous version.
    pub fn restore_version(
        &self,
        commit_id: &str,
        create_new_version: bool,
    ) -> io::Result<Project> {
        VcsOperations::restore_version(&self.repo, commit_id, create_new_version)
    }

    /// Previews project state from a previous version without modifying active branch HEAD.
    pub fn preview_version(&self, commit_id: &str) -> io::Result<Project> {
        let commit = self.repo.read_commit(commit_id)?;
        let snapshot = self.repo.read_snapshot(&commit.snapshot_id)?;
        snapshot.decode_project()
    }

    /// Combines (merges) another branch or commit into the active branch line.
    /// If `expected_head_commit_id` is supplied, rejects stale combinations if HEAD moved.
    pub fn combine_branches(
        &self,
        source_commit_id: &str,
        resolutions: Option<&ConflictResolutionMap>,
        expected_head_commit_id: Option<&str>,
    ) -> io::Result<CombineResult> {
        VcsOperations::combine_branches(
            &self.repo,
            source_commit_id,
            resolutions,
            expected_head_commit_id,
        )
    }

    /// Reverts commit `commit_id` on the active branch line (inverse delta as a
    /// new single-parent commit; history is never rewritten). Multi-parent
    /// commits revert against their first parent.
    pub fn revert_commit(
        &self,
        commit_id: &str,
        resolutions: Option<&ConflictResolutionMap>,
        expected_head_commit_id: Option<&str>,
    ) -> io::Result<DeltaResult> {
        VcsOperations::revert_commit(&self.repo, commit_id, resolutions, expected_head_commit_id)
    }

    /// Applies commit `commit_id` from this branch's history or any branch
    /// line onto the active branch line (new single-parent commit). The source
    /// commit must not already be incorporated into the active branch.
    pub fn cherry_pick(
        &self,
        source_commit_id: &str,
        resolutions: Option<&ConflictResolutionMap>,
        expected_head_commit_id: Option<&str>,
    ) -> io::Result<DeltaResult> {
        VcsOperations::cherry_pick(&self.repo, source_commit_id, resolutions, expected_head_commit_id)
    }

    /// Builds the deterministic render dependency manifest for the active
    /// project state. Rebuilt on demand (never stored); byte-identical for
    /// identical project content and application version.
    pub fn render_dependency_manifest(&self) -> io::Result<RenderManifest> {
        let project = self.load_active_project()?;
        Ok(build_render_manifest(&project, &self.repo.meta.application_version.clone()))
    }

    /// Creates an independent milestone tag on a version.
    pub fn create_milestone(
        &self,
        commit_id: &str,
        name: &str,
        description: Option<String>,
        color: Option<String>,
        is_protected: bool,
    ) -> io::Result<MilestoneRef> {
        let _ = color; // Stored in milestone metadata if needed
        self.repo
            .create_milestone_guarded(commit_id, name, description.as_deref(), is_protected)
    }

    /// Deletes a milestone tag (protected milestones must be unprotected first).
    pub fn delete_milestone(&self, milestone_id: &str) -> io::Result<()> {
        self.repo.delete_milestone(milestone_id)
    }

    /// Updates milestone metadata or protection status (§10.1.1).
    pub fn update_milestone(
        &self,
        milestone_id: &str,
        name: Option<&str>,
        description: Option<&str>,
        protected: Option<bool>,
    ) -> io::Result<MilestoneRef> {
        self.repo
            .update_milestone(milestone_id, name, description, protected, None)
    }

    /// Unprotects a protected milestone (§10.1.1, Invariant I16).
    pub fn unprotect_milestone(&self, milestone_id: &str) -> io::Result<MilestoneRef> {
        self.repo.unprotect_milestone(milestone_id)
    }

    /// Rolls back branch pointer backwards with an automatic safety reference.
    pub fn rollback_branch(
        &self,
        branch_id: &str,
        target_commit_id: &str,
    ) -> io::Result<Project> {
        VcsOperations::rollback_branch(&self.repo, branch_id, target_commit_id)
    }

    /// Verifies repository integrity.
    pub fn verify_integrity(&self) -> io::Result<IntegrityReport> {
        VcsMaintenance::verify_integrity(&self.repo)
    }

    /// Runs repository v1 -> v2 migration runner conforming to §10.1, §10.3, §15.14, and Runbook F.
    pub fn migrate_v1_to_v2(&mut self) -> io::Result<MigrationReport> {
        migrate_v1_to_v2(&mut self.repo)
    }

    /// Lists all active transactions whose state blocks repository mutations
    /// (`Conflict` or `RecoveryRequired`).
    pub fn list_blocking_transactions(&self) -> io::Result<Vec<BlockingTransactionSummary>> {
        let views = TransactionManager::scan_active_views(&self.repo.root)?;
        Ok(views
            .into_iter()
            .filter(|v| v.status.blocks_mutations())
            .map(|v| BlockingTransactionSummary {
                txn_id: v.intent.id.clone(),
                operation: v.intent.operation,
                status: v.status,
                publication_stage: publication_stage_from_evidence(&self.repo.root, &v.intent.id),
                refs_generation_before: v.intent.refs_generation_before,
                compensation_started: v.compensation_started,
                compensation_completed: v.compensation_completed,
            })
            .collect())
    }

    /// Abandons a blocking `Conflict` transaction without overwriting newer refs.
    pub fn abandon_conflict(&self, txn_id: &str) -> io::Result<()> {
        TransactionManager::abandon_conflict(&self.repo, txn_id)
    }

    /// Resolves a blocking `Conflict` transaction by explicitly re-materializing the
    /// provided project state under a fresh resolving transaction.
    pub fn resolve_conflict(&self, txn_id: &str, resolved_project: &Project) -> io::Result<()> {
        TransactionManager::resolve_conflict(&self.repo, txn_id, resolved_project)
    }
}
