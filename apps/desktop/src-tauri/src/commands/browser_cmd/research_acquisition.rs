//! Domain module: research_acquisition.rs

use crate::*;
use super::super::*;

pub(crate) fn browser_asset_provenance(
    source_url: Option<String>,
    page_url: Option<String>,
    session_id: Option<String>,
    filename: String,
    sha256: String,
) -> AssetProvenance {
    let canonical = source_url.clone().or(page_url.clone());
    let source_domain = canonical.as_ref().and_then(|url| {
        url.split("://")
            .nth(1)
            .and_then(|rest| rest.split('/').next())
            .map(str::to_owned)
    });
    let _ = (session_id, filename);
    AssetProvenance {
        source_url: canonical.clone(),
        source_domain,
        original_url: source_url,
        creator: None,
        license_name: None,
        license_url: None,
        attribution_required: None,
        commercial_use: None,
        retrieved_at_ms: browser::downloads::now_ms() as i64,
        sha256: sha256,
    }
}

/// NEXT 8 ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â production acquisition command: the complete path from a
/// ranked research candidate to an Octavius media-library asset in one run:
///
/// ```text
/// candidate ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ plan ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ provider ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ fetch ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ validate ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ hash ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ dedup ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢
/// store ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ import
/// ```
///
/// Research state is NEVER mutated: the session pool is only read (ranked
/// in full pool context to find the requested URL, and its recorded walls
/// OR'd into the human gate), and every failure returns an [`AcquisitionReport`] shaped
/// exactly like a success, with the terminal state and the failure named.
/// Tier-3 (`requires_human`) and unsupported requests end before any
/// network action exists ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â plan() excludes them structurally.
#[tauri::command]
pub(crate) async fn octavius_browser_research_acquire(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    task_id: String,
    source_url: String,
    direct_media_url: Option<String>,
    media_kind: String,
    requires_human: Option<bool>,
) -> Result<browser::research_acquisition::AcquisitionReport, String> {
    use browser::acquisition_engine::{fetch_allowed, CancelFlag, EngineConfig};
    use browser::acquisition_registrar::{
        assemble_asset, extension_for_container, find_existing_asset, import_provenance, stored_path_for, AssetAssembly,
    };
    use browser::acquisition_validate::validate_file;
    use browser::research_acquisition::{
        plan, AcquisitionMethod, AcquisitionProvenance, AcquisitionReport, AcquisitionState,
        AcquisitionFailure, DirectHttpProvider, AcquisitionProvider, MediaKind,
        StateTransition, ValidatedAsset,
    };
    use browser::research_scoring::{rank_candidates, ScorePreferences};

    let mut transitions: Vec<StateTransition> = Vec::new();
    let mut record = |state: AcquisitionState, note: String| {
        transitions.push(StateTransition {
            state,
            at_ms: browser::downloads::now_ms(),
            note,
        });
    };

    let kind = match media_kind.trim().to_ascii_lowercase().as_str() {
        "video" => MediaKind::Video,
        "image" => MediaKind::Image,
        other => {
            return Err(format!(
                "AI_ACQUISITION_INVALID_KIND: '{other}' is not video or image"
            ))
        }
    };

    // Read-only research lookup: the candidate pool, the query it was
    // found for, and the domains research already knows are walled. The
    // closure clones all three and mutates nothing ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â acquisition cannot
    // corrupt research state because it never holds a handle to it.
    // Ranking runs over the WHOLE pool, never one candidate in isolation:
    // rank and discard verdicts are pool-relative, and scoring a lone
    // candidate can discard what the pool would keep.
    let (candidates, query, blocked_domains) = {
        let manager = state.browser.lock();
        let mut guard = manager;
        let task_id_key = task_id.clone();
        guard
            .with_research_task(&task_id_key, |task| {
                (
                    task.candidates.clone(),
                    task.query.clone(),
                    task.blocked.keys().cloned().collect::<Vec<String>>(),
                )
            })
            .map_err(|_| format!("AI_ACQUISITION_UNKNOWN_TASK: {task_id}"))?
    };
    let pool = rank_candidates(&query, candidates, &ScorePreferences::default());
    let ranked = match pool
        .ranked
        .into_iter()
        .find(|r| r.candidate.provenance_url == source_url)
    {
        Some(ranked) => ranked,
        None => {
            // A candidate-level rejection, returned as a structured terminal
            // state ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â never an exception. The agent reads `discarded` and
            // moves to the next candidate; a thrown error here would read as
            // "something broke, retry the same thing".
            let reason = pool
                .discarded
                .iter()
                .find(|d| d.candidate.provenance_url == source_url)
                .map(|d| d.reason.message().to_string())
                .unwrap_or_else(|| "did not survive scoring".to_string());
            record(AcquisitionState::Discarded, reason.clone());
            return Ok(AcquisitionReport {
                task_id: task_id.clone(),
                source_url: source_url.clone(),
                provider: DirectHttpProvider.name().to_string(),
                transitions,
                terminal: AcquisitionState::Discarded,
                asset_id: None,
                reused_asset_id: None,
                failure: Some(AcquisitionFailure::Discarded { reason }),
                provenance: None,
                fulfillment: settle_fulfillment(
                    &mut state.browser.lock(),
                    &task_id,
                    &source_url,
                    None,
                    true,
                ),
            });
        }
    };
    let observed_license = ranked.candidate.license.clone();

    // Structural human evidence, OR'd with whatever the caller stated. The
    // agent-facing wrapper accepts a `requiresHuman` flag, and a flag the
    // caller controls must never be able to talk the pipeline PAST a wall:
    // research already recorded this domain as walled, or the candidate is
    // known-blocked, so acquisition stops regardless of what was passed.
    // The flag can only ever ADD caution ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â never remove it.
    let wall_known = blocked_domains
        .iter()
        .any(|domain| domain == &ranked.candidate.source_domain);
    let blocked_asset = matches!(
        ranked.candidate.downloadability,
        browser::research_candidates::Downloadability::Blocked
    );
    let requires_human =
        acquisition_human_gate(requires_human.unwrap_or(false), wall_known, blocked_asset);

    // The direct-media bridge. The URL that may be fetched is the one the
    // BROWSER OBSERVED on this candidate's page and research captured at
    // expand time (tabs are recycled, so this is the only surviving
    // evidence). A caller-supplied URL is treated as a CLAIM, verified
    // against that observed set: naming a URL the page never exposed is
    // refused as unsupported rather than fetched. Nobody can talk this
    // pipeline into a URL the page did not show.
    let observed = crate::browser::research_candidates::select_observed(
        &ranked.candidate.observed_media,
        match kind {
            MediaKind::Video => crate::browser::research_candidates::ObservedMediaKind::Video,
            MediaKind::Image => crate::browser::research_candidates::ObservedMediaKind::Image,
        },
    )
    .map(|media| media.url.clone());
    let effective_url = match (direct_media_url.as_deref(), observed.as_deref()) {
        (Some(claimed), Some(real)) => {
            if claimed.trim() == real {
                Some(real.to_string())
            } else {
                record(
                    AcquisitionState::Unsupported,
                    format!(
                        "claimed direct-media URL does not match what the page exposed ({real}); refusing to fetch an unobserved URL"
                    ),
                );
                return Ok(AcquisitionReport {
                    task_id: task_id.clone(),
                    source_url: source_url.clone(),
                    provider: DirectHttpProvider.name().to_string(),
                    transitions,
                    terminal: AcquisitionState::Unsupported,
                    asset_id: None,
                    reused_asset_id: None,
                    failure: Some(AcquisitionFailure::Unsupported {
                        reason: "claimed direct-media URL was not observed on the source page"
                            .to_string(),
                    }),
                    provenance: None,
                fulfillment: settle_fulfillment(
                    &mut state.browser.lock(),
                    &task_id,
                    &source_url,
                    None,
                    true,
                ),
                });
            }
        }
        (None, Some(real)) => Some(real.to_string()),
        (Some(_), None) => {
            record(
                AcquisitionState::Unsupported,
                "no direct media URL was observed on the source page; a supplied URL cannot substitute for evidence"
                    .to_string(),
            );
            return Ok(AcquisitionReport {
                task_id: task_id.clone(),
                source_url: source_url.clone(),
                provider: DirectHttpProvider.name().to_string(),
                transitions,
                terminal: AcquisitionState::Unsupported,
                asset_id: None,
                reused_asset_id: None,
                failure: Some(AcquisitionFailure::Unsupported {
                    reason: "source page exposed no direct media URL; provider adapters do not exist yet"
                        .to_string(),
                }),
                provenance: None,
                fulfillment: settle_fulfillment(
                    &mut state.browser.lock(),
                    &task_id,
                    &source_url,
                    None,
                    true,
                ),
            });
        }
        (None, None) => None,
    };
    let direct_media_url = effective_url;

    let request = browser::research_acquisition::AcquisitionRequest::from_ranked(
        &ranked,
        &task_id,
        kind.clone(),
        direct_media_url,
        requires_human,
    );
    record(
        AcquisitionState::Planned,
        format!(
            "rank {} score {} observed_media={} direct_url={}",
            request.candidate_rank,
            request.candidate_score,
            ranked.candidate.observed_media.len(),
            if request.direct_media_url.is_some() { "yes" } else { "no" }
        ),
    );

    // Structural human gate: plan() is the only constructor of
    // AllowedAcquisition, so RequiresHuman/Unsupported end here with zero
    // network action, zero staging, zero mutation.
    let allowed = match plan(request.clone()) {
        Ok(allowed) => allowed,
        Err(failure) => {
            let terminal = match &failure {
                AcquisitionFailure::RequiresHuman { .. } => AcquisitionState::RequiresHuman,
                _ => AcquisitionState::Unsupported,
            };
            let reason = terminal_reason(&failure);
            record(terminal, reason);
            // A human gate is not an attempt: the human may clear the wall
            // afterwards, and that retry must stay possible. Every other
            // plan-time refusal is final for this pool state.
            let retryable = !matches!(
                &failure,
                AcquisitionFailure::RequiresHuman { .. }
            );
            return Ok(AcquisitionReport {
                task_id: task_id.clone(),
                source_url: source_url.clone(),
                provider: DirectHttpProvider.name().to_string(),
                transitions,
                terminal,
                asset_id: None,
                reused_asset_id: None,
                failure: Some(failure),
                provenance: None,
                fulfillment: settle_fulfillment(
                    &mut state.browser.lock(),
                    &task_id,
                    &source_url,
                    None,
                    retryable,
                ),
            });
        }
    };

    let provider = DirectHttpProvider;
    let established = match provider.resolve(&allowed) {
        Ok(established) => established,
        Err(failure) => {
            let terminal = match &failure {
                AcquisitionFailure::RequiresHuman { .. } => AcquisitionState::RequiresHuman,
                _ => AcquisitionState::Unsupported,
            };
            let reason = terminal_reason(&failure);
            record(terminal, reason);
            let retryable = !matches!(
                &failure,
                AcquisitionFailure::RequiresHuman { .. }
            );
            return Ok(AcquisitionReport {
                task_id: task_id.clone(),
                source_url: source_url.clone(),
                provider: provider.name().to_string(),
                transitions,
                terminal,
                asset_id: None,
                reused_asset_id: None,
                failure: Some(failure),
                provenance: None,
                fulfillment: settle_fulfillment(
                    &mut state.browser.lock(),
                    &task_id,
                    &source_url,
                    None,
                    retryable,
                ),
            });
        }
    };
    let acquisition_url = established.direct_media_url.clone().unwrap_or_default();
    record(
        AcquisitionState::Acquiring,
        format!("provider={} url={acquisition_url}", provider.name()),
    );

    let staging_dir = {
        let manager = state.browser.lock();
        let short: String = task_id.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
        manager.download_root().join(format!("acquisition-{short}"))
    };
    let _ = tokio::fs::create_dir_all(&staging_dir).await;
    let cleanup = |dir: &std::path::Path| {
        let _ = std::fs::remove_dir_all(dir);
    };

    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|error| format!("AI_ACQUISITION_CLIENT: {error}"))?;
    let config = EngineConfig::default();
    let cancel = CancelFlag::new();
    let fetched = match fetch_allowed(&client, &config, &allowed, &staging_dir, &cancel).await {
        Ok(fetched) => {
            record(
                AcquisitionState::Downloaded,
                format!("{} bytes, HTTP {}, final_url={}", fetched.byte_length, fetched.http_status, fetched.final_url),
            );
            fetched
        }
        Err(failure) => {
            let reason = terminal_reason(&failure);
            record(AcquisitionState::AcquisitionFailed, reason);
            cleanup(&staging_dir);
            return Ok(AcquisitionReport {
                task_id: task_id.clone(),
                source_url: source_url.clone(),
                provider: provider.name().to_string(),
                transitions,
                terminal: AcquisitionState::AcquisitionFailed,
                asset_id: None,
                reused_asset_id: None,
                failure: Some(failure),
                provenance: None,
                fulfillment: settle_fulfillment(
                    &mut state.browser.lock(),
                    &task_id,
                    &source_url,
                    None,
                    true,
                ),
            });
        }
    };

    record(AcquisitionState::Validating, "six-stage byte validation".to_string());
    let facts = match validate_file(&fetched, &kind) {
        Ok(facts) => {
            record(
                AcquisitionState::Validated,
                format!(
                    "container={} codec={} {}x{}",
                    facts.container,
                    facts.codec.as_deref().unwrap_or("?"),
                    facts.width.unwrap_or(0),
                    facts.height.unwrap_or(0)
                ),
            );
            facts
        }
        Err(failure) => {
            let reason = terminal_reason(&failure);
            record(AcquisitionState::ValidationFailed, reason);
            cleanup(&staging_dir);
            return Ok(AcquisitionReport {
                task_id: task_id.clone(),
                source_url: source_url.clone(),
                provider: provider.name().to_string(),
                transitions,
                terminal: AcquisitionState::ValidationFailed,
                asset_id: None,
                reused_asset_id: None,
                failure: Some(failure),
                provenance: None,
                fulfillment: settle_fulfillment(
                    &mut state.browser.lock(),
                    &task_id,
                    &source_url,
                    None,
                    true,
                ),
            });
        }
    };

    let sha256 = octavius_media::media_hash::sha256_of_file(&fetched.staged_path)
        .map_err(|error| format!("AI_ACQUISITION_HASH: {error:#}"))?;
    let content_asset_id = ValidatedAsset::asset_id_for_digest(&sha256);
    record(
        AcquisitionState::Hashed,
        format!("sha256={sha256} content_id={content_asset_id}"),
    );

    let acquired_at = acquisition_iso8601_now();
    let extension = extension_for_container(&facts.container).to_string();
    let provenance = AcquisitionProvenance {
        research_task_id: task_id.clone(),
        candidate_rank: ranked.rank,
        candidate_score: ranked.score.total,
        source_domain: established.source_domain.clone(),
        source_url: established.source_url.clone(),
        canonical_url: established.canonical_url.clone(),
        acquisition_url: fetched.acquisition_url.clone(),
        final_url: fetched.final_url.clone(),
        source_title: established.source_title.clone(),
        acquired_at,
        acquisition_method: AcquisitionMethod::DirectDownload,
        provider: provider.name().to_string(),
        http_status: fetched.http_status,
        content_type: fetched.content_type.clone(),
        byte_length: fetched.byte_length,
        sha256: sha256.clone(),
        observed_license,
        validation_evidence: vec![
            format!("http_status: {}", fetched.http_status),
            format!("content: {} bytes received", fetched.byte_length),
            format!("magic: {} matches {:?}", extension, kind),
            format!("container: {}", facts.container),
            format!(
                "stream: {}x{}",
                facts.width.unwrap_or(0),
                facts.height.unwrap_or(0)
            ),
            format!("codec: {}", facts.codec.as_deref().unwrap_or("unknown")),
        ],
    };

    // Deduplication BEFORE the store creates another logical asset: same
    // bytes, same asset ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â even if the source URL changed.
    let existing = {
        let store = state.store.lock();
        find_existing_asset(&store.project.media_assets, &sha256)
    };
    if let Some(existing_id) = existing {
        record(
            AcquisitionState::Registered,
            format!("deduplicated: bytes already stored as {existing_id}"),
        );
        record(
            AcquisitionState::Imported,
            format!("reused existing asset {existing_id}; content_id={content_asset_id}"),
        );
        cleanup(&staging_dir);
        return Ok(AcquisitionReport {
            task_id: task_id.clone(),
            source_url: source_url.clone(),
            provider: provider.name().to_string(),
            transitions,
            terminal: AcquisitionState::Imported,
            asset_id: Some(existing_id.clone()),
            reused_asset_id: Some(existing_id.clone()),
            failure: None,
            provenance: Some(provenance),
            fulfillment: settle_fulfillment(
                &mut state.browser.lock(),
                &task_id,
                &source_url,
                Some(browser::research_fulfillment::ImportedAssetRef {
                    asset_id: existing_id,
                    sha256,
                    source_url: source_url.clone(),
                    rank: ranked.rank,
                    score: ranked.score.total,
                }),
                true,
            ),
        });
    }

    let assets_dir = state.media.assets_dir();
    let stored = browser::acquisition_registrar::store_validated_file(
        &fetched.staged_path,
        &assets_dir,
        &sha256,
        &extension,
        &provenance,
    )
    .map_err(|error| format!("AI_ACQUISITION_STORE: {error}"))?;
    let _stored_check = stored_path_for(&assets_dir, &sha256, &extension);
    let _asset = assemble_asset(
        &AssetAssembly {
            stored_path: stored.clone(),
            media_kind: kind,
        },
        &facts,
        provenance.clone(),
    );
    record(
        AcquisitionState::Registered,
        format!("stored as {} content_id={content_asset_id}", stored.display()),
    );

    // The existing import tail: revision guard, store commit, cache
    // invalidation, change emission. Acquisition ends where every other
    // import ends ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â it does not invent its own way into the library.
    let octavius_provenance = import_provenance(&provenance);
    let imported = commit_staged_import(&app, &state, &stored, octavius_provenance, None)
        .map_err(|error| format!("AI_ACQUISITION_IMPORT: {error}"))?;
    record(
        AcquisitionState::Imported,
        format!("media asset {} content_id={content_asset_id}", imported.id),
    );
    cleanup(&staging_dir);
    Ok(AcquisitionReport {
        task_id: task_id.clone(),
        source_url: source_url.clone(),
        provider: provider.name().to_string(),
        transitions,
        terminal: AcquisitionState::Imported,
        asset_id: Some(imported.id.clone()),
        reused_asset_id: None,
        failure: None,
        provenance: Some(provenance),
        fulfillment: settle_fulfillment(
            &mut state.browser.lock(),
            &task_id,
            &source_url,
            Some(browser::research_fulfillment::ImportedAssetRef {
                asset_id: imported.id,
                sha256,
                source_url: source_url.clone(),
                rank: ranked.rank,
                score: ranked.score.total,
            }),
            true,
        ),
    })
}

/// NEXT 8.3 ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â declare (or read) the asset goal for a research task.
///
/// For requests that ask for files, the terminal objective is yield, not
/// coverage: this goal is what every acquisition report's `fulfillment`
/// block measures against. Declaring a goal changes nothing about how
/// research discovers, scores, budgets or walls ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â it only starts counting.
/// `requested_assets` must be at least 1 and never shrinks below what is
/// already imported.
#[tauri::command]
pub(crate) fn octavius_browser_research_fulfill(
    state: State<'_, AppState>,
    task_id: String,
    requested_assets: usize,
) -> Result<browser::research_fulfillment::FulfillmentVerdict, String> {
    if requested_assets == 0 {
        return Err("AI_FULFILLMENT_INVALID_GOAL: requested_assets must be at least 1".into());
    }
    let mut manager = state.browser.lock();
    manager
        .with_research_task(&task_id, |task| {
            let goal = task.asset_goal.get_or_insert_with(|| {
                browser::research_fulfillment::AssetGoal::new(requested_assets)
            });
            goal.requested = goal
                .requested
                .max(requested_assets)
                .max(goal.imported.len());
            let snapshot = goal.clone();
            browser::research_fulfillment::assess(
                task,
                &snapshot,
                &browser::research_budget::ResearchBudget::MEDIA_WEB,
                &browser::research_session::ResearchObjective::default(),
            )
        })
        .map_err(|_| format!("AI_FULFILLMENT_UNKNOWN_TASK: {task_id}"))
}

/// The acquisition human gate, as one testable rule.
///
/// The agent-facing wrapper accepts a caller-stated `requires_human` flag,
/// and a flag the caller controls must never be able to talk the pipeline
/// PAST a wall. So the flag is only ever allowed to ADD caution: the gate
/// is a logical OR over the caller's evidence and research's own recorded
/// evidence. Passing `false` when a domain is walled does not open the
/// gate ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â it simply fails to close one that was already closed.
pub(crate) fn acquisition_human_gate(
    requested: bool,
    wall_known: bool,
    blocked_asset: bool,
) -> bool {
    requested || wall_known || blocked_asset
}

/// Record an acquisition terminal against the task's asset goal (when one
/// exists) and return the fresh fulfillment verdict for the report.
///
/// Every terminal EXCEPT `RequiresHuman` records the attempt: a refused,
/// failed or imported URL must not come back around, or the agent loop
/// spins. `RequiresHuman` deliberately does NOT record ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the human may
/// clear the wall afterwards, and that retry must stay possible.
///
/// Only the goal ledger is touched. Candidates, outcomes, ledger,
/// discovery state: never.
fn settle_fulfillment(
    manager: &mut browser::runtime::BrowserRuntimeManager,
    task_id: &str,
    source_url: &str,
    import: Option<browser::research_fulfillment::ImportedAssetRef>,
    record_attempt: bool,
) -> Option<browser::research_acquisition::FulfillmentProgress> {
    let verdict = manager
        .with_research_task(task_id, |task| {
            let goal = task.asset_goal.as_mut()?;
            if record_attempt {
                goal.record_attempt(source_url);
            }
            if let Some(asset) = import {
                goal.record_import(asset);
            }
            let snapshot = goal.clone();
            Some(browser::research_fulfillment::assess(
                task,
                &snapshot,
                &browser::research_budget::ResearchBudget::MEDIA_WEB,
                &browser::research_session::ResearchObjective::default(),
            ))
        })
        .ok()??;
    Some((&verdict).into())
}

fn terminal_reason(failure: &browser::research_acquisition::AcquisitionFailure) -> String {
    use browser::research_acquisition::AcquisitionFailure;
    match failure {
        AcquisitionFailure::RequiresHuman { reason } => reason.clone(),
        AcquisitionFailure::Unsupported { reason } => reason.clone(),
        AcquisitionFailure::Discarded { reason } => reason.clone(),
        AcquisitionFailure::DownloadFailed { reason } => reason.clone(),
        AcquisitionFailure::ValidationFailed { stage, detail } => {
            format!("{stage:?}: {detail}")
        }
    }
}

/// Current UTC time as RFC 3339 (`2026-10-04T12:34:56Z`). No date crate
/// for one field: days-to-civil directly.
fn acquisition_iso8601_now() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = now.div_euclid(86_400);
    let secs = now.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        secs / 3600,
        (secs % 3600) / 60,
        secs % 60
    )
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[tauri::command]
pub(crate) async fn octavius_browser_import_download(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    download_id: String,
    expected_revision: Option<u64>,
) -> Result<ImportResult, String> {
    let (path, source_url, page_url, session_id, filename) = {
        let manager = state.browser.lock();
        let filename = manager.download_filename(&download_id);
        let path = browser::downloads::newest_download(manager.download_root(), &filename)?;
        let source_url = manager.download_source_url(&download_id);
        let observation = manager.status().observation;
        (
            path,
            source_url,
            observation.as_ref().map(|o| o.url.clone()),
            manager.status().session_id,
            filename,
        )
    };
    let provenance = browser_asset_provenance(source_url, page_url, session_id, filename, {
        octavius_media::media_hash::sha256_of_file(&path).map_err(|error| format!("{error:#}"))?
    });
    commit_staged_import(&app, &state, &path, provenance, expected_revision)
}

/// Shared tail for fileÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢library imports: revision guard, store commit,
/// cache invalidation, and change emission. Used by the browser download
/// path and the native media fetch path alike. The caller supplies provenance
/// (including the content hash); the file on disk is imported as-is.
pub(crate) fn commit_staged_import(
    app: &tauri::AppHandle,
    state: &State<'_, AppState>,
    path: &std::path::PathBuf,
    provenance: AssetProvenance,
    expected_revision: Option<u64>,
) -> Result<ImportResult, String> {
    let mut store = state.store.lock();
    if let Some(expected) = expected_revision {
        if store.revision() != expected {
            return Err("PROJECT_REVISION_STALE".into());
        }
    }
    let imported = import_media_file_with_provenance(&mut store, path, Some(provenance))
        .map_err(|error| format!("{error:#}"))?;
    let revision = store.revision();
    let audio_revision = store.audio_revision();
    let changed = vec!["mediaAssets".to_string()];
    state.invalidate_render_caches();
    emit_project_changed(app, revision, changed, audio_revision);
    let ext = path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    Ok(ImportResult {
        id: imported.id,
        name: imported.name,
        source_name: imported.source_name,
        kind: imported.kind,
        duration_ms: imported.duration_ms,
        width: imported.width,
        height: imported.height,
        fps: imported.fps,
        rotation_deg: imported.rotation_deg,
        vfr: imported.vfr,
        path: imported.path,
        size_bytes: imported.size_bytes,
        mime: mime_for_extension(&ext).into(),
        storage_mode: imported.storage_mode.as_str().to_string(),
        content_hash: imported.hash.clone(),
    })
}

/// Cancel only the synchronous checkpoints owned by this import while the
/// caller holds the Store lock. Never reconstruct history from a snapshot.
fn rollback_browser_import(store: &mut Store, checkpoint: &octavius_core::model::Project) -> Result<(), String> {
    while store.in_batch() {
        let depth = store.batch_depth();
        store.cancel_batch(true);
        if store.batch_depth() >= depth {
            return Err("IMPORT_ROLLBACK_FAILED".into());
        }
    }
    if &store.project != checkpoint {
        return Err("IMPORT_ROLLBACK_FAILED".into());
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn octavius_browser_add_to_timeline(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    download_id: String,
    target_track_id: Option<String>,
    drop_time_ms: Option<f64>,
    expected_revision: Option<u64>,
) -> Result<DropMediaResult, String> {
    let (path, source_url, page_url, session_id, filename) = {
        let manager = state.browser.lock();
        let filename = manager.download_filename(&download_id);
        let path = browser::downloads::newest_download(manager.download_root(), &filename)?;
        let source_url = manager.download_source_url(&download_id);
        let observation = manager.status().observation;
        (
            path,
            source_url,
            observation.as_ref().map(|o| o.url.clone()),
            manager.status().session_id,
            filename,
        )
    };
    // Capture before hashing. The final check is under the commit lock.
    let origin = { state.store.lock().fence() };
    let hash = octavius_media::media_hash::sha256_of_file(&path)
        .map_err(|error| format!("{error:#}"))?;
    let provenance = browser_asset_provenance(source_url, page_url, session_id, filename, hash);
    let (outcome, before, after, changed, audio_revision, invalidate, project) = {
        let mut store = state.store.lock();
        if store.fence() != origin || expected_revision.is_some_and(|r| store.revision() != r) {
            return Err("PROJECT_REVISION_STALE".into());
        }
        if store.in_batch() {
            return Err("legacy edit batch in progress".into());
        }
        let before = store.revision();
        let checkpoint = store.snapshot();
        store.begin_batch();
        let mut outcome = (|| -> Result<_, String> {
            let imported = import_media_file_with_provenance(&mut store, &path, Some(provenance))
                .map_err(|error| format!("{error:#}"))?;
            let intent = DropIntent {
                asset_id: imported.id, name: imported.name, file_type: imported.kind,
                src: imported.path, duration_ms: imported.duration_ms.unwrap_or(0.0),
                source_in_ms: None, source_out_ms: None,
                width: imported.width.unwrap_or_default() as f64,
                height: imported.height.unwrap_or_default() as f64,
                fps: 0.0, drop_time_ms, target_track_id, color: None,
            };
            Ok(octavius_app::timeline_ops::commit_external_drop(&mut store, &intent))
        })();
        let mut invalidate = false;
        if store.batch_depth() != 1 {
            // Only this synchronous owner can be present under the lock.
            // Unwind any leaked nested checkpoints before the outer one.
            outcome = Err("IMPORT_BATCH_INVARIANT".into());
        }
        if matches!(&outcome, Ok(drop) if drop.success) {
            store.end_batch();
            let valid = matches!(&outcome, Ok(drop) if drop.clip_id.as_ref()
                .is_some_and(|id| store.project.clips.contains_key(id)));
            if store.in_batch() || !valid {
                outcome = Err("IMPORT_COMMIT_INVARIANT".into());
                invalidate = true;
            } else {
                invalidate = true;
            }
        } else {
            invalidate = true;
            if let Err(error) = rollback_browser_import(&mut store, &checkpoint) {
                outcome = Err(error);
            }
        }
        let (after, changed, audio_revision) = revision_and_changed(&store);
        let project = store.project.clone();
        (outcome, before, after, changed, audio_revision, invalidate, project)
    };
    if invalidate { state.invalidate_render_caches(); }
    if after != before {
        emit_project_changed(&app, after, changed, audio_revision);
    }
    let outcome = outcome?;
    let project = serde_json::to_value(project).map_err(|error| error.to_string())?;
    Ok(DropMediaResult {
        success: outcome.success,
        error: outcome.error,
        clip_id: outcome.clip_id,
        track_id: outcome.track_id,
        created_track: outcome.created_track,
        project,
    })
}

/// Structured extraction from ONE explicit https:// URL.
///
/// Local and free: the embedded browser reads the page into a persistent
/// visible tab and a dependency-free DOM parse shapes it to the requested
/// schema. No LLM call, no network request, no API key. Fields the page does
/// not expose come back in `missing` with `partial: true`. The legacy worker
/// is unreachable from here by construction: extraction takes the host.
#[tauri::command]
pub(crate) async fn octavius_research_extract(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    url: String,
    schema: serde_json::Value,
) -> Result<serde_json::Value, String> {
    state.browser_host.ensure_with_entry(&app, browser_host_profile_dir(&app), "research-extract")?;
    research::research_extract(
        &state.ai,
        &state.browser,
        &state.browser_host,
        &app,
        url,
        schema,
    )
    .await
}



#[cfg(test)]
mod import_rollback_tests {
    use super::*;

    #[test]
    fn nested_import_failure_restores_outer_checkpoint_without_history() {
        let mut store = Store::new("original");
        let checkpoint = store.snapshot();
        let revision = store.revision();
        let audio_revision = store.audio_revision();
        store.begin_batch();
        assert!(store.dispatch(octavius_core::commands::set_project_name("imported")));
        store.begin_batch();
        assert!(store.dispatch(octavius_core::commands::set_project_name("partial drop")));
        assert_eq!(store.batch_depth(), 2);
        rollback_browser_import(&mut store, &checkpoint).unwrap();
        assert_eq!(store.project, checkpoint);
        assert_eq!(store.batch_depth(), 0);
        assert!(!store.can_undo());
        assert!(store.revision() > revision);
        assert!(store.audio_revision() > audio_revision);
    }
}
