use octavius_vcs::{
    maintenance::VcsMaintenance,
    operations::SaveVersionResult,
    VcsEngine,
};
use std::env;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: vcs_cli <command> [args...]");
        return Ok(());
    }

    let project_dir = PathBuf::from(r"D:\Octavius_Studio_Native\apps\desktop\src-tauri");
    let project_id = "197ed709-0bd6-4b09-8081-45e78b082e83";
    let engine = VcsEngine::open_or_init(&project_dir, project_id)?;

    match args[1].as_str() {
        "status" => {
            let active = engine.repo.get_head_branch()?;
            let head_commit = if let Some(ref hid) = active.head_commit_id {
                engine.repo.read_summary(hid).ok()
            } else {
                None
            };
            println!("Active Branch: {} ({})", active.name, active.id);
            if let Some(hc) = head_commit {
                println!("HEAD Commit: {} (v{}, msg: {:?})", hc.commit_id, hc.sequence_number, hc.message);
            }
        }
        "create-branch" => {
            let name = &args[2];
            let color = args.get(3).cloned();
            let branch = engine.create_branch(name, None, color)?;
            println!("Created branch: {} ({}) with color {}", branch.name, branch.id, branch.color);
        }
        "switch-branch" => {
            let name = &args[2];
            let branches = engine.repo.list_branches()?;
            let b = branches.iter().find(|b| b.name == *name || b.id == *name)
                .ok_or_else(|| format!("Branch {} not found", name))?;
            let proj = engine.switch_branch(&b.id)?;
            println!("Switched to branch: {} (has_project={})", b.name, proj.is_some());
        }
        "save" => {
            let msg = args.get(2).cloned().unwrap_or_else(|| "Save from CLI".to_string());
            let active = engine.repo.get_head_branch()?;
            let current_head = active.head_commit_id;
            let snapshot = if let Some(ref head) = current_head {
                let commit = engine.repo.read_commit(head)?;
                let snap = engine.repo.read_snapshot(&commit.snapshot_id)?;
                snap.decode_project()?
            } else {
                octavius_core::fixtures::create_test_project("test")
            };

            let mut modified = snapshot;
            let now_s = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
            modified.name = format!("Modified at {}", now_s);
            // Add a track to ensure project is semantically modified
            let tid = format!("t_{}", now_s);
            modified.tracks.insert(tid.clone(), octavius_core::model::Track {
                id: tid.clone(),
                track_type: octavius_core::model::TrackType::Video,
                group: octavius_core::model::TrackGroup::Video,
                name: format!("Track for {}", msg),
                order: modified.tracks.len() as i32,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                paired_track_id: None, format: None,
            solo: false,
            applied_effects: vec![],
            });

            let SaveVersionResult { commit_id, is_new, summary } = engine.save_version(&modified, Some(msg), None, None)?;
            println!("Saved version {}: commit_id={}, is_new={}", summary.sequence_number, commit_id, is_new);
        }
        "milestone" => {
            let name = &args[2];
            let active = engine.repo.get_head_branch()?;
            let head = active.head_commit_id.ok_or("No head commit")?;
            let m = engine.create_milestone(&head, name, Some("Milestone created via CLI".to_string()), None, false)?;
            println!("Created milestone: {} ({}) for commit {}", m.name, m.id, head);
        }
        "combine" => {
            let source_branch_name = &args[2];
            let branches = engine.repo.list_branches()?;
            let b = branches.iter().find(|b| b.name == *source_branch_name || b.id == *source_branch_name)
                .ok_or_else(|| format!("Branch {} not found", source_branch_name))?;
            let source_head = b.head_commit_id.as_deref().ok_or("Source branch has no commits")?;
            let res = engine.combine_branches(source_head, None, None)?;
            match res {
                octavius_vcs::CombineResult::Success { commit_id, .. } => {
                    println!("Clean merge combine successful! Merge commit_id={}", commit_id);
                }
                octavius_vcs::CombineResult::Conflict { conflicts, .. } => {
                    println!("Merge conflicts detected: {} conflicts", conflicts.len());
                }
            }
        }
        "diff" => {
            let base = &args[2];
            let target = &args[3];
            let diff_report = engine.compare_versions(base, target)?;
            println!("{}", serde_json::to_string_pretty(&diff_report)?);
        }
        "revert" => {
            let commit_id = &args[2];
            match engine.revert_commit(commit_id, None, None)? {
                octavius_vcs::DeltaResult::Reverted { commit_id, revert_of, .. } => {
                    println!("Revert forward commit created: commit_id={} (revert of {})", commit_id, revert_of);
                }
                octavius_vcs::DeltaResult::Conflict { conflicts, .. } => {
                    println!("Revert has conflicts with subsequent edits: {} conflicts; nothing published", conflicts.len());
                }
                other => {
                    eprintln!("unexpected revert result: {:?}", other);
                }
            }
        }
        "restore" => {
            let commit_id = &args[2];
            let proj = engine.restore_version(commit_id, true)?;
            println!("Restored version {} into active branch (project name={})", commit_id, proj.name);
        }
        "gc" => {
            let report = VcsMaintenance::garbage_collect(&engine.repo, Duration::from_secs(0), false)?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        "verify" => {
            let report = engine.verify_integrity()?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        cmd => {
            eprintln!("Unknown command: {}", cmd);
        }
    }

    Ok(())
}
