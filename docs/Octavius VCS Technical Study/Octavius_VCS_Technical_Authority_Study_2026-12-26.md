# Octavius Studio VCS — Technical Authority Study

**Date:** 26 December 2026  
**Workspace:** `D:\Octavius_Studio_Native`  
**Branch:** `production-readiness...origin/production-readiness`  
**Report type:** Read-only architecture, behavior, status, and qualification study

**Read-only status:** No source, repository data, configuration, test fixture, or working-tree file was modified during the investigation. The only output is this report file.

## Evidence labels

- **[F]** Verified directly in the current source, tests, or this session's test run.
- **[G]** Documented Git behavior, with official Git documentation linked.
- **[D]** Octavius product/design decision from the governing contract.
- **[I]** Inference from current code that still needs explicit validation.
- **[U]** Unresolved question or unproven property.

---

# Executive verdict

**Octavius VCS is a substantial, architecturally serious engine, but it is not a production-available product feature on 26 December 2026.**

The decisive facts are:

1. **It is switched off at both control layers.** The TypeScript bridge has `const VCS_ENABLED = false` at `apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:29-37`; the Rust state guard also has `pub const VCS_ENABLED: bool = false` at `apps/desktop/src-tauri/src/state/core.rs:44`. Every ordinary VCS call therefore silently no-ops on the TypeScript side, regardless of engine completeness.
2. **The current test suite is red.** The full run on this checkout produced **81 test binaries, 622 passed, 5 failed**. This replaces the older 621-passed, zero-failure result from the 15 December audit.
3. **History-changing commands do not uniformly protect unsaved live edits.** Only branch switch has the explicit `current_revision != saved_revision` guard at `apps/desktop/src-tauri/src/commands/vcs.rs:258-266`. Combine, restore, rollback, revert, and cherry-pick can replace the working project without that precondition.
4. **The second half of the product's core history decision is missing.** Three-way **Combine Work** exists. A first-class **Transfer Selected Changes** operation from an arbitrary version does not exist in the engine facade, command surface, or UI. Cherry-pick of an entire commit is not equivalent.
5. **The engine's lower-level transaction and integrity work is the strongest part of the system.** Content addressing, immutable objects, a content-addressed repository, transactional journals, recovery checks, refs-manifest compare-and-swap, integrity verification, GC safety, and crash/fault-injection tests are real. The gap is between that strong core and the user-facing product contract.

**Recommendation:** do not activate VCS to close the visibility issue. Finish the existing engine and qualify it. The dependency order below is deliberately safety-first.

---

# 1. Git Architecture Study

## 1.1 Principles worth preserving

Git's architecture is not "branches and version history" in the abstract. Its reliable foundation consists of the following mechanisms.

### Content-addressed object database

Git stores data as objects addressed by a hash of their contents: blobs for file contents, trees for directory structure, commits for snapshots plus history, and tags for named commit references. Identity is derived from content, not from a path or mutable pointer. See [Git Internals: Git Objects](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects) and the [Git glossary](https://git-scm.com/docs/gitglossary). **[G]**

Useful consequences to preserve:

- identical content is stored once;
- a commit identifies a complete state, not just a diff;
- tampering or corruption changes the identifier and can be detected by verification.

### Immutable commits and movable references

A commit records parent commit identifiers, a root tree, author/committer data, and a message. Ref updates are separate from commit creation. Branches are pointers to commits; `HEAD` normally identifies the checked-out branch. See [Git Internals: Git References](https://git-scm.com/book/en/v2/Git-Internals-Git-References), [git-branch](https://git-scm.com/docs/git-branch), and [gitglossary](https://git-scm.com/docs/gitglossary). **[G]**

This separation is the heart of non-destructive history: moving a branch need not destroy old commits immediately.

### Commit DAG and ancestry

Commits form a directed acyclic graph through parent links. Branch histories are paths through that graph, not necessarily linear lists. Merge bases are ancestor computations, not timestamps or "the previous version in the UI". See [git-merge-base](https://git-scm.com/docs/git-merge-base). **[G]**

### Three-way merge

Given base `B`, ours `O`, and theirs `T`, a merge applies each side's changes relative to the common ancestor. Unrelated edits may combine; overlapping incompatible edits conflict. See [git-merge](https://git-scm.com/docs/git-merge). **[G]**

Git's merge is fundamentally a text/tree merge. It does not understand that two edits to the same effect parameter are semantically compatible, or that a clip's media asset identity and its placement on a timeline must merge together. Octavius cannot treat "Git merge" as the complete answer for a video editor.

### Index and working tree are separate

Git separates the working tree, the index (staging area), and the object database. Commits are made explicitly. `git status` compares these states; `git diff` has different meanings depending on what is being compared. See [Git Internals: Git Index](https://git-scm.com/book/en/v2/Git-Internals-Git-Index). **[G]**

Git's index is an implementation choice, not an end in itself. Octavius should preserve the separation of live work from committed history, not the need for a staging area.

### Destructive and non-destructive history operations are distinct

Git exposes different operations for different intents:

- [git-commit](https://git-scm.com/docs/git-commit) creates a new commit.
- [git-restore](https://git-scm.com/docs/git-restore) copies content into the working tree/index.
- [git-revert](https://git-scm.com/docs/git-revert) creates a new commit that reverses an earlier change.
- [git-reset](https://git-scm.com/docs/git-reset) moves a ref and can also rewrite the working tree/index.
- [git-cherry-pick](https://git-scm.com/docs/git-cherry-pick) transfers the change introduced by a commit onto another line of history.
- [git-stash](https://git-scm.com/docs/git-stash) sets work aside temporarily.

The product requirement that restore should default to a new version is closer to Git's revert-like new-commit pattern than to `git reset --hard`. **[G][D]**

### Recovery, validation, and collection are separate systems

Git's history is not a crash-recovery plan by itself. Relevant mechanisms include:

- [git-reflog](https://git-scm.com/docs/git-reflog): records reference movement; useful for finding lost refs.
- [git-fsck](https://git-scm.com/docs/git-fsck): verifies object connectivity and validity.
- [git-gc](https://git-scm.com/docs/git-gc) and [git-pack-objects](https://git-scm.com/docs/git-pack-objects): reorganise storage and remove unreachable data under stated conditions.
- [git-worktree](https://git-scm.com/docs/git-worktree): independent working trees with their own index and checked-out state.

Octavius needs equivalents, but it also has an additional need Git does not have: **application crash recovery for a live editor project must remain independent of version history**. **[D]**

## 1.2 What Octavius should not copy

These are useful Git features but poor first-order mappings for this product:

- **The index/staging area.** Video editors manage projects, not files to stage individually. A save-version action should snapshot the coherent working project.
- **Git's text conflict markers and line-oriented diff.** A timeline needs field-, entity-, and relationship-aware diffs.
- **Git's working-tree model for media.** Original media can be huge external assets. Versioning should track identity, references, provenance, and dependency verification, not silently copy gigabytes of footage into commits.
- **Remotes, submodules, shallow clones, hooks, rebase, signed commits, and server workflows.** These solve collaboration and distribution problems outside the requested initial product boundary.
- **Byte/tree-level merge as the semantic verdict.** It can be a storage or fallback mechanism, but not the definition of video-domain merge correctness.

---

# 2. Git-to-Octavius Concept Mapping

**Legend:** **A** — Git principle preserved; **B** — Git principle extended for Octavius's domain; **C** — Octavius-specific behavior; **D** — Not required initially.

| Area | Git concept | Class | Octavius treatment and current status |
|---|---|---|---|
| Storage | Content-addressed blobs, trees, commits | **A** | Octavius uses content-addressed snapshots and commits, with a repository manifest. It does not mirror Git's per-file blob/tree layout. |
| Identity | SHA hash of content | **A** | SHA-256 is used for content identity. Canonicalization strips transient UI state before hashing. |
| History | Commit DAG with parent links | **A** | Implemented. Merge bases are computed from the DAG, not from the displayed history list. |
| Refs | Branch refs and HEAD | **A** | Implemented with an authoritative refs manifest. |
| History safety | Immutable existing commits | **A** | Intended and structurally enforced: new operations append commits rather than mutating old commit objects. |
| Creation | Explicit commits | **A** | Save Version is explicit. Ordinary edits, autosave, undo/redo, and crash recovery must not create versions. |
| Branching | Branch from any commit | **A** | Implemented via branch creation from a selected commit. |
| Merge | Merge base + three-way merge | **A** | Implemented centrally. Current paths use `find_unique_merge_base`, conflict resolution, and three-way merge. |
| Merge | Merge commits with two parents | **A** | Combine creates history, not a working-tree-only replacement. |
| Merge | Text conflict markers | **D** | Replaced by structured semantic conflicts with explicit resolution types. |
| Merge | Domain semantic merge | **B** | The central merge engine understands Octavius entities and is the correct production direction. Adapter merge implementations still contain stale contract-only stubs. |
| Merge | Stale-head protection | **B** | Combine needs an expected head at the Tauri boundary; combining with a stale expected head is rejected. |
| History | Cherry-pick | **A/B** | Whole-commit cherry-pick exists and produces a new commit. It is not the product's "Transfer Selected Changes". |
| History | Revert | **A** | Revert creates new history rather than deleting old commits. It does not protect unsaved live edits at the command boundary. |
| History | Restore by new version | **B** | Default product mode is a new version representing the old state. The API also exposes a destructive `create_new_version=false` mode. |
| History | Reset/rollback | **A/C** | Rollback moves a branch. The current command does not take an expected head and does not guard dirty live work. |
| History | Stash | **D** | Ordinary editing is protected by the editor's own recovery/autosave system, not a Git-style stash. |
| Index | Staging area | **D** | Deliberately omitted. The live project is the working state; a version saves it explicitly. |
| Working tree | Tracked file checkout | **B** | The "working tree" is the live editor project. The engine must detect dirty project state semantically/canonically. |
| Working tree | Protect unsaved work before switch | **B** | Implemented at the branch switch command. Other history mutators do not consistently do this. |
| Preview | Isolated historical checkout / worktree | **B/C** | Implemented as an isolated in-process historical preview session. It is not a permanent Git worktree. |
| Comparison | Text/tree diff | **B** | Octavius needs semantic diffs of clips, effects, transitions, keyframes, captions, audio, grading, media, and settings. |
| Transfer | Apply selected changes from another commit | **B** | Required product operation. **Missing.** No engine facade, command, or UI transaction implements this selection concept. |
| Recovery | Reflog | **B** | A reflog implementation exists; transaction journal and recovery-candidate logic are separate and also exist. |
| Recovery | fsck / reachability | **A** | `verify_integrity` and dependency verification exist. |
| GC | gc and deletion of unreachable objects | **A** | GC exists with reference and lease awareness. Branch deletion, part of the full lifecycle, is not exposed. |
| Tags | Annotated tags | **A/B** | Implemented as milestones, with description, protection, update, delete, and membership. Milestone color is accepted at the API but not stored today. |
| Concurrency | Ref locking / compare-and-swap | **B** | Octavius uses a repository lock, refs-manifest CAS, and expected-head checks. This should remain stricter than Git's normal text workflow. |
| Transactions | Atomic publication of refs + project files | **C** | Append-only transaction intent/journal, staging, compensation, and recovery-required states. Deliberate extension beyond Git's commit semantics. |
| Schema | Commit/snapshot schema versioning | **B** | `format`, schema version, and project schema version are stored. Migrations exist. |
| Migration | Repository/schema migration | **B** | V1→V2 migration exists and is tested, though the current migration test suite has one failure. |
| Media | Git LFS | **D** | Octavius should use media identity and dependency manifests, not LFS as the design. |
| Media | Rendering dependencies | **B** | Render-dependency manifests and verification exist. Media bytes are not committed. |
| Remotes | Push/fetch/pull | **D** | Not required initially. |
| Collaboration | Worktrees | **D** | Historical preview is not a collaboration worktree. |
| Hooks | Git hooks | **D** | Not required initially. |
| Rewriting | Rebase/interactive rebase | **D** | Not required initially. The non-destructive history model should not depend on rewriting published line history. |
| Forgery protection | Signed commits | **D** | Not required initially. |
| Debugging | Blame, bisect | **D** | Not required initially. |
| Storage optimisation | Packfiles | **D** initially, performance concern later | Full snapshots are the current object model; large projects need measurement and potentially delta strategies. |
| Remote identity | Shallow/submodule | **D** | Not applicable initially. |

### Important classification decision

**Combine Work and Transfer Selected Changes must remain separate.**

- **Combine Work** answers: "What is the merged state of these two histories, using their common ancestor?" It is an ancestry-aware merge and must produce a merge commit and explicit conflicts.
- **Transfer Selected Changes** answers: "Take these particular clips, effect stacks, grading nodes, captions, markers, or other selected fields from version X and apply them to the current working project." It is not equivalent to cherry-picking a whole commit and not equivalent to restoring an entire version.

Current code supports whole-version restore and whole-commit cherry-pick, plus subsystem-level candidate saves. None is the requested user-selectable transfer operation.

---

# 3. Product and Use-Case Specification

## 3.1 Core product model

| Object | Authority | Meaning |
|---|---|---|
| **Working Project** | Editor live state; Rust command projection for persistence | The continuously edited project. Ordinary edits here do not create versions. |
| **Version (commit)** | VCS engine | An explicit, immutable historical snapshot plus metadata and parent links. |
| **Version History** | VCS engine | All reachable commits and references. |
| **Branch** | VCS engine | A movable line of work with a head commit; independent from other branches. |
| **Milestone** | VCS engine | Named, protected reference to a version. |
| **Preview Session** | Rust preview subsystem | An isolated, read-only rendering of a historical state. |
| **Recovery Candidate** | Application persistence subsystem | Recoverable uncommitted work, explicitly not a version. |
| **Render Dependency Manifest** | Rust manifest/verification subsystem | A recorded description of the inputs and assumptions needed to reproduce a historical render. |

## 3.2 Governing user-visible rules

1. Simply editing the project never creates a permanent version. **[D]**
2. Autosave, undo/redo, and crash recovery remain independent of VCS and never create commits. **[D]**
3. "File → Save" and "Save Version" are conceptually separate. A plain file save does not version the work. **[D]**
4. Save Version is explicit and may require a user-authored name/message. **[D]**
5. Restoring an old version creates a new version by default. **[D]**
6. Branch switching must warn or block on unsaved edits; it must not silently discard them. **[D]**
7. Existing versions are immutable. New work always adds history. **[D]**
8. Combine Work and Transfer Selected Changes are separate user actions with different safety rules. **[D]**
9. Historical preview must not alter the active project, active branch, or HEAD. **[D]**
10. Media and project identity must not be reduced to filename/path alone. **[D]**
11. A "clean", "verified", "missing media", or "healthy" status must be backed by engine state, not inferred decoration. **[D]**

## 3.3 Primary use cases

| ID | Use case | Acceptance condition |
|---|---|---|
| UC-1 | Save Version manually | New immutable commit appears in history; working project and branch remain consistent; ordinary edits remain uncommitted until this action. |
| UC-2 | Explore history | User can view the DAG, branch lines, version metadata, milestones, and active HEAD. |
| UC-3 | Compare two versions | User sees an exact, field-aware summary of changed clips, clips moved, effects, transitions, keyframes, captions, grading, audio, media and project settings. |
| UC-4 | Restore an old version | A new version representing the old state is created by default. Working project is replaced only after durable publication or explicit damaging consent. |
| UC-5 | Preview a historical version | Historical project renders in isolation; live edits, HEAD, and file state remain untouched; ending preview restores live transport state. |
| UC-6 | Create a branch from a historical version | New branch starts at the selected commit and is independent. |
| UC-7 | Switch branches safely | User is blocked from losing unsaved edits; target branch materializes only after validation and a successful durable write. |
| UC-8 | Combine Work | Common ancestor is found from the DAG; semantic three-way merge succeeds or returns precise conflicts. Success produces a merge commit. |
| UC-9 | Resolve merge conflicts | User can choose a side or supply a validated value for each conflict; no implicit silent "ours" fallback exists for unresolvable conflict classes. |
| UC-10 | Transfer Selected Changes | User selects specific clips/effects/grading/captions/etc. in a source version and applies them to the current branch, with preview and a record of what was transferred. |
| UC-11 | Revert an earlier commit | A new inverse-history commit is produced; earlier history remains intact. |
| UC-12 | Cherry-pick a commit | The change from a chosen commit is applied on the current branch through the same safety/merge pipeline. |
| UC-13 | Create and manage milestones | Named milestone points to a commit; protected milestones cannot be deleted without explicit unprotect. |
| UC-14 | Verify repository integrity | User can inspect object, snapshot, commit, ref, and dependency integrity. |
| UC-15 | Recover from interrupted automation | Interrupted transaction is detected and blocks further mutations until explicitly resolved/abandoned. |
| UC-16 | Collect unreachable objects | GC removes only unreachable, unprotected, lease-free objects under guard. |
| UC-17 | Relink moved media | Project records that a file is unavailable or mismatched rather than pretending it is intact. |
| UC-18 | Work on a large project | Version operations remain usable at realistic clip/effect counts and many commits. |

## 3.4 Non-goals for first activation

- Multi-user real-time collaboration or a hosting service.
- Git remotes, server workflows, hooks, and GitHub-style review.
- Arbitrary file versioning of source media.
- Automatic branching or automatic commits.
- Replacing the editor's recovery journal with VCS history.

---

# 4. Operation Semantics and Behavioral Contracts

## 4.1 Required invariants

- **INV-1 (Explicit history).** Only an explicit save/version operation creates a version.
- **INV-2 (Stable history).** Existing commit objects and reachable history are not rewritten.
- **INV-3 (Consistent identity).** A version's snapshot is derived from canonical project content; the same canonical state has the same snapshot ID.
- **INV-4 (Publish then expose).** The UI may not be told that a history operation succeeded until refs/object publication is durable.
- **INV-5 (Protect unsaved work).** Any operation that replaces live project state must require a clean working project or explicit discard intent.
- **INV-6 (Concurrency check).** Any operation with a precondition on a branch head must accept and verify an expected head.
- **INV-7 (Atomic resolution).** A combination that cannot be resolved must not publish a partial merge as success.
- **INV-8 (Preview isolation).** Preview is read-only and must not change the repository, active branch, or working project.
- **INV-9 (Recovery independence).** Crash recovery of uncommitted work must not create a commit or branch.
- **INV-10 (GC safety).** GC must not delete anything reachable from branches, history, milestones, active transactions, recovery leases, or required repository metadata.

## 4.2 Operation contracts

| Operation | Required precondition | Repository effect | Live-project effect | Current implementation |
|---|---|---|---|---|
| **Save Version** | Active branch exists; no blocking transaction; live project is valid. | Create immutable snapshot/commit if state differs from current head; update branch head through transaction/CAS. | Persist the canonical working project; synchronise saved revision. | Implemented at engine; release gate disables exposure. |
| **Create Branch** | Source commit exists. | New ref. No history rewrite. | None. | Implemented. |
| **Switch Branch** | Clean working project; target exists; no blocking recovery/conflict state. | HEAD branch selection changes. | Target materialized only after validation and durable write. | Dirty guard present at command boundary (`apps/desktop/src-tauri/src/commands/vcs.rs:258-266`). |
| **Restore Version** | Access to chosen commit; clean work if replacing the live project. | Safe mode: new commit representing old state. Destructive mode: branch-head movement. | Replaces working project. | Exists, but command has no dirty guard (`apps/desktop/src-tauri/src/commands/vcs.rs:323-343`). |
| **Rollback Branch** | Expected head, clean live state, selected ancestry. | Moves branch head to older commit. | Replaces working project. | No expected head and no dirty guard (`apps/desktop/src-tauri/src/commands/vcs.rs:514-533`). |
| **Combine Work** | Source and active heads resolve to a common merge base; caller supplies current expected head; live project is clean. | New merge commit with both parents and merged snapshot. Conflict returns without publishing a partial merge. | On success, replaces live project with merged projection. | Expected head is enforced (`apps/desktop/src-tauri/src/commands/vcs.rs:427-441`). No dirty-working-project precondition enforced. |
| **Transfer Selected Changes** | Source version and selection set valid; conflict policy explicit. | Applies only selected semantic units and records a new version on active line. | Updates live project after successful transfer. | **Not implemented.** No command, facade method, or UI transaction represents this operation. Whole-commit cherry-pick is not a substitute. |
| **Resolve Conflict** | Transaction is in `Conflict` state; supplied project passes publication validation. | Records explicit resolution and completes or compensates transaction. | Materializes resolved project only after validation. | Implemented. Explicit resolution handling; defaultless choices should be rejected by API/UI planner. |
| **Abandon Conflict** | Transaction in conflict state; current refs match the precise before- or target-image. | Restores before-image; refuses to overwrite unrelated refs. | Returns working project to pre-operation state. | Implemented with refusal on unrelated publication. |
| **Revert** | Chosen commit has valid inverse change; expected head should be supplied. | Creates a new commit; does not delete old history. | Replaces live project with reverted result. | Exists. Expected head optional; dirty guard missing. |
| **Cherry-pick** | Chosen commit and current branch state known; expected head should be supplied. | Applies commit through merge/delta pipeline and creates new commit. | Replaces live project after success. | Exists. Expected head optional; dirty guard missing. |
| **Rollback Branch** | Clean working project; expected current head; selected target is ancestor. | Moves branch head, with safety history retained. | Replaces live project with target version. | No expected-head parameter; no dirty guard. |
| **Verify Integrity** | Repository available and not in a blocking state. | Read-only verification of commits, snapshots, refs and reachable structure. | None. | Implemented and tested at engine level. |
| **Garbage Collection** | No active transaction; lease protection; branch/milestone reachability established. | Removes only provably unreachable objects. | None. | Implemented with guards and tests. |
| **Scan/Recover Crash Candidates** | Recovery files exist. Must be independent of VCS history. | No version or branch created. | Restores uncommitted work and deliberately does not mark it versioned-clean. | Four recovery commands implemented independently of VCS gate; not version history. |

## 4.3 State-transition model

The core publication path is a write-ahead transaction:

1. Acquire the repository lock.
2. Refuse operations if any transaction is in `Conflict` or `RecoveryRequired`.
3. Capture an immutable transaction intent, including the before/after refs image.
4. Write and verify staged snapshot/commit/object content.
5. Publish refs through a compare-and-swap manifest update.
6. Append commit/journal facts and project the working state.
7. Mark the transaction committed, or compensate and mark a blocking state if a durability step fails.

The important design property is that **"commit object exists" and "operation succeeded" are not identical statements**. A failure after ref publication may leave a transaction that must be resolved or recovered rather than silently claiming completion. This is correct and should remain; it is not merely defensive decoration.

## 4.4 Dirty-state contract

The editor currently defines dirty state as `current_revision != saved_revision` for branch switching, with an additional disk-vs-HEAD verification in the branch engine. This is only partially applied:

- Branch switch checks it before replacing the live project.
- Combine, restore, rollback, revert, and cherry-pick can obtain the merged or restored project and overwrite live project state without checking it.
- The fix must be a single shared operation hazard: **"requires clean working project."** Every history mutator that materializes a different project must use that same guard and return a structured `WorkingTreeDirty` response. It must not exist only in the UI.

## 4.5 Preview contract

Historical preview should resolve a commit ID **inside the engine or repository** and then build an isolated render context. Today the renderer sends a project value and a commit label to the preview command (`apps/desktop/src-tauri/src/historical_preview.rs:60-71`). That is isolated at render time, but it makes the preview trust the frontend's view of history. The authoritative design should be:

`commit_id → engine snapshot → preview session`, never `frontend-supplied project → preview`.

---

# 5. Edge-Case Catalogue

| ID | Scenario | Required behavior | Current risk / handling |
|---|---|---|---|
| E-01 | No versions exist and the user opens history | Show explicit empty state; do not fabricate a version. | UI must derive from real engine state; VCS currently disabled. |
| E-02 | Project has no saved path / is untitled | Do not claim durable version persistence where no repository can be bound; offer save/project binding. | Must be verified end to end at activation. |
| E-03 | Saving a version with no project changes | Return existing head or create only per explicit dedupe contract; never silently create an unexplained duplicate. | Save path contains identical-snapshot deduplication. |
| E-04 | Ordinary edit, autosave, undo or recovery candidate occurs | No version, no branch, no HEAD movement. | Correct by design; must remain a regression-test invariant. |
| E-05 | Branch created from root, latest, or historical version | Branch starts at exactly that commit and is independent. | Implemented. |
| E-06 | Branch switch with unsaved edits | Refuse and preserve live project. | Guarded at command boundary. |
| E-07 | Restore/rollback/combine with unsaved edits | Refuse unless user explicitly discarded or saved. | **Not uniformly guarded.** |
| E-08 | Combine with unrelated histories | Refuse with explicit no-merge-base result; do not silently choose a side. | Engine uses explicit merge-base computation. |
| E-09 | Combine where one head is an ancestor | Return appropriate no-op or already-contained result without manufacturing false merge. | Covered by engine logic; needs command-level test. |
| E-10 | Conflicting field edits | Return structured conflict; no default value and no silent "ours". | Domain conflict resolution exists; recent UI planner changes require continued testing. |
| E-11 | Two operations target same head concurrently | Exactly one expected-head publication wins; other fails as stale. | Refs-manifest CAS and expected-head checks exist. |
| E-12 | Stale UI after another window advances the branch | Reject stale action. | Combine requires expected head; restore/rollback need same standard. |
| E-13 | Crash before object staging | No ref movement, no false success. | Journal/recovery design covers this. |
| E-14 | Crash after ref publication before journal completion | Transaction enters recovery-required state; never hide uncertainty. | Covered by transaction tests. |
| E-15 | Disk full / permission failure / Windows sharing violation | Operation fails closed; no half-applied project or version. | Write-failure tests exist; actual Windows and power-loss qualification still required. |
| E-16 | Torn transaction journal or conflicting before/after images | Block future mutations until explicitly resolved; refuse unsafe compensation. | Implemented in conflict/recovery code. |
| E-17 | Corrupt object or missing referenced commit and ancestor | Integrity verification reports corruption and impacted history clearly. | Engine verification exists; UI consumption must be verified. |
| E-18 | Media renamed, moved, or replaced; same filename, different bytes | Never treat filename alone as identity; report missing or changed dependency. | **Partial.** Content hash validated only when already present (`rust/engine/crates/octavius-vcs/src/adapter/media.rs:198-207`); engine does not prove every asset has one. |
| E-19 | Asset referenced by a clip is deleted from the version | Reject candidate with named dangling-reference error; leave history untouched. | Intended and tested; one related durability test currently fails on byte-comparison expectations. |
| E-20 | Proxies, LUTs, fonts, plug-ins, generated media, external dependencies unavailable | Chosen version listed but marked non-reproducible with specific missing dependency classes. | Render/dependency inspection exists; dependency identity and UI completeness need qualification. |
| E-21 | Fractional frame rate such as 23.976 or ambiguous 17.5 | Preserve/derive exact timebase; flag ambiguous cases; never approximate silently. | Timebase migration exists; current ambiguity test fails. |
| E-22 | Nested sequences, retiming, duplicate instances | Merge and compare by stable entity identity plus domain semantics; do not compare by tracks only. | Domain merge coverage exists; full coverage requires domain-by-domain matrix. |
| E-23 | Schema upgrade or opening snapshot from newer schema | Read supported versions exactly; reject unsupported versions without partial writes. | Schema version and migration tooling exist; migration test must be reconciled. |
| E-24 | Project folder copied or Save As used | Never attach an unrelated repository; define whether history follows project or starts fresh. | Project-scoped `.octavius-vcs` prevents silent sharing by default, but copy/move policy needs explicit product test. |
| E-25 | Multi-file/project media root move | Resolve dependencies relative to explicit roots; do not rewrite historical paths without versioned recording. | Needs end-to-end qualification. |
| E-26 | Very large projects and long histories | Bounded memory and acceptable time bounds; no whole-repository scan on every UI refresh. | Scale benchmark exists; no current large-project acceptance evidence in this audit. |
| E-27 | Milestone protects commit GC would otherwise consider unreachable | GC must retain it; protected milestone deletion must be explicit. | Milestone protection exists. |
| E-28 | Repository data partially missing but versioned project exists | Fail closed and never reinitialize over evidence of prior use. | `open_or_init` includes prior-use evidence checks. |

---

# 6. Repository Architecture and Data Model

## 6.1 Physical structure

The repository is project-scoped, inside the project directory under `.octavius-vcs` (`rust/engine/crates/octavius-vcs/src/repository/mod.rs`). Key components:

- **`repository.json`** — repository metadata including project identity, repository schema version and creation time.
- **`HEAD`** — active branch reference.
- **`refs.json` (refs manifest)** — authoritative branch, milestone and safety references. Publication is transactional and compare-and-swap guarded.
- **Object store** — content-addressed snapshot and commit objects. Verified format identifiers include `octavius.snapshot` and `octavius.commit` (`rust/engine/crates/octavius-vcs/src/objects.rs:14-15`).
- **Transaction store** — immutable intents plus append-only journals for transaction status, compensation and conflict events.
- **Projection/working project** — the editor's `.octavius` project state; the engine's active project is read from the branch head snapshot when a head exists (`rust/engine/crates/octavius-vcs/src/lib.rs:147-164`).
- **Reflog, milestones, migration and recovery support** — separate persisted components around the core history.

## 6.2 Snapshot model

An Octavius snapshot is **not** a Git tree of per-file blobs. It is a canonicalized project description for the video editor:

- project identity and settings;
- sequences and their timebases;
- clips and track memberships;
- media asset identities and provenance;
- effects, transforms, transitions and keyframes;
- grading, caption, text, mask, audio and related domain state;
- structural links and relationships between entities;
- references to external media and render dependencies.

Canonicalization strips transient UI state such as playhead, zoom, scroll, selection and ignored export progress, then hashes the resulting canonical project bytes (`rust/engine/crates/octavius-vcs/src/canonical.rs:68-84`). This is a sound extension of Git's idea: version identity is semantic project identity, not UI session identity.

## 6.3 Commit model

Commit objects include:

- content address ID;
- parent commit IDs;
- snapshot ID;
- sequence number;
- timestamp and optional message/author;
- project schema version;
- application version;
- originating branch and optional auxiliary manifest references.

The crucial invariant is that history is append-only: a commit's parents and snapshot must not be rewritten. Branch movement is a separate operation.

## 6.4 Media model

Media files stay external to the VCS object store. The version records:

- stable asset ID;
- name/path;
- storage mode;
- optional import-time content hash;
- provenance and licensing metadata;
- proxy and review state;
- decode strategy and native path;
- render dependencies derived from the project.

This is the correct general strategy for large video assets. However, it does not yet fully meet the product requirement for strong historical reproducibility:

- `content_hash` is optional and only format-checked when present.
- The VCS does not compute or independently verify a missing hash.
- A version can therefore contain metadata that is syntactically valid but insufficient to prove the source bytes were the bytes used.

The editor's import pipeline may supply the hash, but the VCS contract should distinguish "verified bytes," "legacy unhashed asset," and "unavailable dependency" explicitly.

## 6.5 Durability design

The code uses file and directory synchronization, staged temp files, atomic replacement, repository locks and verified projections. Tests cover rename failures, journal append failures, compensation failures and subprocess crash recovery. This is substantially stronger than a toy version store.

What is not established by source inspection alone:

- power-loss durability on the actual supported Windows filesystems;
- filesystem behavior under antivirus/sharing locks;
- durability of every create/rename sequence across volumes;
- long-term behavior of repositories written by future application versions.

Those are qualification work, not assumptions to discharge mentally.

---

# 7. API and State-Transition Specification

## 7.1 Layers

```
Editor UI
  → TypeScript native VCS client
  → Tauri command boundary
  → Rust VcsEngine facade
  → Repository / transaction / merge engine
  → Project-scoped filesystem repository
```

Boundary rule:

- **Rust/engine** owns history, repository integrity, transaction state and version identity.
- **Editor** owns the live working project.
- **TypeScript/Tauri** coordinates and projects state; it is not a second history authority.

Historical preview is currently a slight exception: the renderer supplies the project to be previewed. It should be changed so commit resolution happens from the repository.

## 7.2 API surface

Current command layer:

- **31 command definitions** in `apps/desktop/src-tauri/src/commands/vcs.rs`, including save, graph, versions, compare, branches, restore, combine, revert, cherry-pick, milestones, dependency verification, rollback, integrity, GC and conflicts.
- **3 historical-preview commands** in `apps/desktop/src-tauri/src/historical_preview.rs:205-237`.
- **4 crash-recovery commands** that intentionally do not use the VCS kill switch because recovery is independent of version history.

All other VCS commands are subject to `ensure_vcs_engine()`. The TypeScript client also has a hard-disabled switch (`apps/editor-ui/src/features/editor/bridge/native-vcs-client.ts:29-37`).

## 7.3 Required API contracts

Every history operation should expose, explicitly:

- active branch and expected head;
- whether the live project is clean or dirty;
- result category: success, conflict, stale-head, dirty-worktree, blocking-transaction, validation-failure, integrity-failure;
- a stable machine-readable code for UI decisions, not only a generic bare-string error.

Missing API concepts:

1. **`worktree_status`** (clean/dirty, reason, current revision vs saved revision) as one authoritative operation.
2. **Expected-head coverage for every head-moving operation**, not only combine.
3. **Transfer-selected-changes request/response** with a selection schema and conflict representation.
4. **Server-side resolution of preview commit IDs**.
5. **A public branch-deletion operation** with protection and reachability rules.

## 7.4 Publication state machine

Transaction event types include intent, completion, conflict, recovery-required, compensation, and ref publication events. The UI must never flatten these into a single boolean. Principal states:

- no operation;
- operation prepared but not published;
- refs published / operation completed;
- conflict requiring explicit resolution;
- recovery required — other mutations blocked;
- compensated / safely abandoned.

User-visible labels must be derived from these states. "Saved" is not synonymous with "visible in history," and "restored" is not synonymous with "new version committed."

---

# 8. Current Implementation Status Matrix

| Capability | Status in current tree | Evidence / caveat |
|---|---|---|
| Content-addressed snapshot storage | Strong, implemented | Canonical snapshot IDs, repository objects. |
| Commit DAG and merge bases | Implemented | Tests cover LCA cases and merge graphs. |
| Branch refs and independent branches | Implemented | Branch create/switch present. |
| Explicit Save Version | Implemented but gated | Reachable only through disabled VCS path. |
| Ordinary edit / autosave independence | Intended and structurally separate | Must be guarded by tests; no history automatically created by version engine itself. |
| Branch switch dirty guard | Implemented | Explicit revision check at command boundary. |
| Dirty guards on restore/rollback/combine/revert/cherry-pick | **Incomplete** | Do not uniformly protect unsaved live work. |
| Semantic comparison | Implemented at engine level | Diff tests cover clips, keyframes, captions, rotoscope and dependencies; completeness needs domain matrix. |
| Historical preview isolation | Implemented at renderer level | Isolated preview context exists; commit provenance supplied by frontend. |
| Three-way Combine Work | Implemented and improved | Expected-head protection and conflict planner present. |
| Conflict resolution | Implemented | Explicit resolution and abandon paths exist. |
| Transfer Selected Changes | **Missing** | No facade/command/UI operation. |
| Restore-as-new-version | Implemented | Default product mode plus destructive mode both exposed. |
| Revert and cherry-pick | Implemented but meet safety gaps | Expected head optional; dirty guard missing. |
| Rollback | Implemented but weaker safety | No expected-head or dirty guard. |
| Milestones | Implemented | Protected delete requires unprotect; color parameter accepted but not stored. |
| Render dependency manifest and verification | Partially implemented | Asset/path/identity checks exist; full historical reproducibility not yet qualified. |
| Media identity | Partial | Identity and provenance exist; content hash may be absent and is not computed by VCS. |
| Repository integrity verification | Implemented | Engine tests and DAG/index checks exist. |
| Safe GC | Implemented | Guarded collection with reachability/lease tests. |
| Crash/transaction recovery | Strong | Multiple fault-injection tests. |
| Recovery of live uncommitted work | Implemented separately | Correctly outside VCS history. |
| Schema/repository migration | Implemented but currently red | Migration tests present; one fails on ambiguity expectation. |
| Branch deletion | **Missing API** | No obvious facade/command surface found. |
| Scale qualification | Not established | Benchmark harness exists; no acceptance result established in this audit. |
| TypeScript/UI integration | Built but disabled | Client returns null for every VCS call while gate is off. |
| Production activation | **Off** | Both TS and Rust kill switches are false. |

**Test evidence from this session:** full `octavius-vcs` suite, 81 binaries, **622 passed, 5 failed**. The five failures are in media durability and media deletion pipelines plus a v1→v2 ambiguity migration test. The failures should not be waved away as "probably test-only": at minimum the production gate is red and the tests do not agree with current canonicalization/migration behavior.

Failing tests:

- `durability_item12_test::test_media_assets_byte_identical_across_fresh_process_reopen`
- `durability_item12_test::test_media_lifecycle_branch_merge_restore_reopen`
- `durability_item12_test::test_rejected_invalid_media_candidate_preserves_persisted_state`
- `media_deletion_pipeline_test::deletion_under_clip_reference_is_rejected_and_everything_survives`
- `migration_runner_test::test_v1_to_v2_derives_exact_timebase_and_flags_ambiguous`

---

# 9. Defect and Missing-Feature Register

| ID | Severity | Finding | Impact | Required resolution |
|---|---|---:|---|---|
| VCS-01 | **P0 / release blocker** | VCS is disabled at both TS and Rust boundaries. | No user can use the feature; engine strength is not product availability. | One explicit activation decision, capability inventory, and controlled enablement—not two independent silent gates. |
| VCS-02 | **P0 / data safety** | Combine, restore, rollback, revert and cherry-pick can replace live project state without a uniform dirty guard. | Unsaved edits can be lost even though branch switch protects them. | One shared clean-worktree precondition and dirty-response contract across all materializing mutators. Add command-level regression tests. |
| VCS-03 | **P0 / product contract** | Transfer Selected Changes is not implemented. | The explicit dual-operation model is incomplete; combine and cherry-pick cannot satisfy it. | Add selection semantics and a versioned transaction. Preserve Combine Work separately. |
| VCS-04 | **P0 / verification** | Current test suite is not green: 5 failures across media durability/deletion and migration. | Production qualification cannot pass. | Reconcile tests against canonical probe normalization and migration semantics; fix real regressions if normalization is the bug. |
| VCS-05 | **P1 / design debt** | Media, markers, fonts and library adapters have contract-only merge stubs returning ours. | If accidentally used as transaction paths, they silently discard "theirs"; currently central merge owns production behavior. | Either implement or make stub unreachable and enforce that through the registry contract. |
| VCS-06 | **P1 / dependency integrity** | Media `content_hash` is optional and VCS does not compute it. | Historical reconstructed renders may refer to different bytes with the same metadata. | Define managed/legacy/linked asset identity classes; require verified bytes for new managed imports; surface "identity unproven" in dependency reports. |
| VCS-07 | **P1 / trust boundary** | Historical preview accepts a project from the renderer plus a commit label. | A stale or wrong project can be labeled as a historical version; repository authority bypassed for preview. | Resolve `commit_id → snapshot` server-side. |
| VCS-08 | **P2 / correctness** | Zstd write/read branches share Gzip implementation. | Compressed object format is mislabeled when Zstd is selected; future interop/migration can break. | Either implement real Zstd or reject that codec on write. Verify existing data before enablement. |
| VCS-09 | **P1 / lifecycle completeness** | No public safe branch-deletion operation. | Users cannot complete branch lifecycle; GC/reference cleanup story incomplete. | Implement deletion with protection rules, reachability protection and explicit recovery behavior. |
| VCS-10 | **P2 / verification** | No accepted large-project performance evidence in this audit. | Unknown behavior at 5,000+ clips and long histories. | Run and record scale benchmarks on reference machines; define acceptable latency/memory budgets. |
| VCS-11 | **P2 / honesty** | UI health/status fields need field-by-field validation against engine DTOs. | Visible status could overstate repository/media integrity. | Make all status fields derive from authoritative Rust data; add contract tests for every displayed value. |
| VCS-12 | **P2 / product wording** | Restore exposes both a safe default and a destructive non-new-version mode. | Users may not understand which one preserves history. | Make safe mode the obvious default; label destructive mode explicitly and require confirmation. |

---

# 10. Test and Fault-Injection Strategy

## 10.1 What already exists

The engine has extensive tests—not merely happy-path unit tests. Existing coverage includes:

- transaction lifecycle and compensation;
- refs-manifest CAS contention;
- stale branch identity rejection;
- crash/recovery after publication;
- Windows rename-failure injection and compensation;
- journal append failures;
- DAG/merge-base cases;
- media deletion/reference validation;
- schema migration and recovery;
- integrity and GC.

This is a valuable foundation and should not be replaced.

## 10.2 Required layers

| Layer | Required tests |
|---|---|
| Unit/domain | Canonicalization, diff semantics, conflict classification, media dependency validation, timebase/schema coercion. |
| Repository | Content addressing, corrupt objects, refs/manifest consistency, lock contention, GC reachability, migration. |
| Engine operation | Save, branch, switch, restore, combine, revert, cherry-pick, resolve/abandon, rollback under success and failure. |
| Command boundary | All 34 VCS/recovery/preview commands; expected-head and dirty-state handling; structured errors; gating behavior. |
| UI | No fabricated status, correct dirty prompts, conflict resolution, disabled state, no dead actions. |
| End-to-end desktop | Open project → edit → Save Version → branch → switch → combine → restore → preview → crash → recovery. Use real Tauri path, not only direct Rust calls. |
| Regression | Property tests for no automatic versions during autosave/undo/recovery; no partial publication. |

## 10.3 Fault-injection phases

Inject failure at each boundary:

1. before repository lock;
2. after intent is written;
3. during object/snapshot write;
4. after snapshot fsync but before commit creation;
5. after commit object write but before ref publication;
6. during refs-manifest CAS;
7. after refs publication but before journal completion;
8. during working-file projection;
9. after file persistence but before live hydration;
10. during UI response delivery.

Expected results:

- no partial claim of success;
- refs and committed history remain readable or transaction is explicitly blocked;
- no silent reinitialization;
- next open surfaces actionable recovery/conflict state;
- retry is safe and idempotent where specified.

## 10.4 Windows-specific qualification

The supported platform must explicitly test:

- sharing-violation failure while a renderer or decoder holds a file;
- atomic replace behavior on NTFS and any supported removable/network filesystems;
- case-insensitivity and long paths;
- antivirus/backup tools racing with writes;
- directory fsync behavior where supported;
- cleanup of staging files after failure;
- repository on a temporarily unavailable network or external drive.

A process-kill test is not a power-loss test. Real power interruption and journaling-filesystem behavior must be part of qualification if durability is advertised.

## 10.5 Current failures

The five red tests need triage in this order:

1. Determine whether **probe normalization is intentionally changing persisted media representation**. If yes, fix tests to compare normalized semantic content rather than pre-normalization hashes.
2. Confirm the deletion-rejection test's production invariant: rejected candidate must not change HEAD or persisted assets. Explicit semantic assertions must pass even if byte-hash comparison needs normalization.
3. Fix the v1→v2 migration test so a legacy repository is actually constructed with the legacy ambiguity; a current-schema snapshot cannot prove legacy migration.
4. Add a rule that all durability assertions compare canonical project state after format normalization, never raw struct JSON before normalization.

Until these tests are green and their intent clarified, there is no defensible production claim.

---

# 11. Production Qualification Criteria

VCS may be described as production-qualified only when all of the following are true.

## 11.1 Functional contract

- Every UC-1 through UC-18 has a passing end-to-end test through the actual desktop path.
- Save Version is explicit; autosave, undo/redo and recovery never create versions.
- Combine Work and Transfer Selected Changes have separate, independently tested operations.
- Branching, restore, preview, compare, milestones, rollback, revert and cherry-pick are available and correctly labeled.
- Branch switch and every live-state-replacing operation reject dirty projects unless the user explicitly discards.
- Restore defaults to a new version; destructive mode is explicit and warned.

## 11.2 Integrity and safety

- No history operation is reported successful before durable publication.
- Expected-head/compare-and-swap checks cover every ref-moving path.
- Corrupt objects, torn journals and inconsistent refs produce explicit blocking errors, never silent repair or silent loss.
- GC cannot delete objects reachable from branches, commits, milestones, active transactions or recovery leases.
- Reinitialization over prior-use evidence is refused.
- Recovery is independent of VCS and does not fabricate a version.

## 11.3 Verification

- Required VCS suite: zero failures, zero unexplained ignored tests.
- TypeScript contract tests and Rust command tests pass.
- Repository migration tests pass with realistic legacy fixtures.
- Fault injection at all publication phases passes with no silent success or partial corruption.
- Actual Windows durability validation complete on supported filesystems.
- Integrity verification and dependency verification exercised against real corrupted/missing fixtures.

## 11.4 Scale and performance

Owner-approved budgets must exist before activation. As a provisional qualification target:

- Operations on project scale fixtures (50, 500 and 5,000 clips) are measured and recorded.
- Large-project save/restore/combine paths have bounded memory and do not scan the entire repository per UI refresh.
- p95 save and reopen times, repository size and object counts are recorded and accepted.
- No correctness regressions under concurrency and long histories.

These numbers are acceptance criteria to be agreed, not measured results. The current benchmark harness is evidence that measurement exists, not evidence that the engine is fast enough.

## 11.5 UI integrity

- Every displayed branch, dirty flag, retention count, media state, dependency state and health status is backed by an engine field.
- Disabled or unavailable actions are disabled with reasons; they do not fabricate success.
- Stale-head responses are surfaced as "history changed; refresh," not as generic failure.
- Error messages distinguish unsaved work, conflict, corruption, missing dependency and system failure.

## 11.6 Operability

- A support diagnosis path exists for blocked transactions, corrupt repositories and missing media.
- Logs identify repository path, operation, transaction ID and recovery action without leaking media contents.
- Backup/restore and project move/copy behavior is documented and tested.
- Known limitations are visible to users and support.

**Qualification verdict:** currently **not qualified**. The blockers are activation gating, non-uniform dirty protection, the missing transfer operation, and the five failing tests. Even after those, durability and scale evidence remain open.

---

# 12. Dependency-Ordered Implementation Roadmap

This is a completion sequence for the **existing engine**, not a proposal to build a second VCS.

## Phase 0 — Reconcile the ground truth

**Goal:** make evidence current and green.

- Triage the five failing tests; identify normalization-aware assertions and genuine regressions.
- Confirm repository/command counts and capability inventory.
- Produce one authoritative list of every VCS command and whether it is gated.
- Decide the single activation-control design. Do not enable production yet.

**Exit criterion:** VCS test suite green, gate inventory complete, no ambiguity about production state.

## Phase 1 — Close safety holes

**Goal:** no operation can silently discard live edits or publish against a stale head.

- Implement one shared clean-worktree precondition.
- Apply it to restore, rollback, combine, revert and cherry-pick.
- Require and verify expected heads for every ref-moving operation.
- Add structured errors for dirty-worktree and stale-head.
- Add command tests for each.

**Exit criterion:** all materializing operations reject dirty state; all head-moving operations enforce expected head.

## Phase 2 — Complete repository lifecycle semantics

**Goal:** branch and recovery lifecycle is coherent.

- Add safe branch deletion with protection/reachability rules.
- Confirm destructive vs safe restore semantics at command and UI levels.
- Validate schema migration from real legacy repositories.
- Complete media identity classification: verified, legacy, linked, unavailable.
- Verify render-dependency reports accurately classify missing/changed assets.

**Exit criterion:** complete lifecycle tests pass; no overclaim of media integrity.

## Phase 3 — Finish core history operations

**Goal:** reliable save, switch, restore, revert, cherry-pick, compare, preview and combine at the command layer.

- Convert all engine outcomes into stable structured DTOs.
- Make preview resolve commit IDs server-side.
- Complete semantic diff coverage by domain.
- Harden conflict classes and remove silent-ours behavior.
- Consolidate adapter merge contracts or make stub paths unreachable.

**Exit criterion:** domain-by-domain merge/diff matrix passes, including unresolved conflict behavior.

## Phase 4 — Implement Transfer Selected Changes

**Goal:** deliver the second half of the product's core history model.

- Define the selectable semantic unit model (clip, effect stack, grading, caption, audio, transition, keyframe set, etc.).
- Define application semantics: replace, add, preserve identity, conflict behavior, dependency implications.
- Implement a versioned, atomic transfer transaction.
- Surface preview and conflict handling in the UI.
- Never conflate this with whole-commit cherry-pick.

**Exit criterion:** explicit selection transfer passes end-to-end tests with no silent merge or loss.

## Phase 5 — UI integration and honest status

**Goal:** the feature is discoverable and accurately represented.

- Enable all required actions through one controlled capability path.
- Make every status field authoritative.
- Implement dirty, stale-head, conflict, missing-media and blocked-recovery views.
- Ensure naming matches mental model: Save Version, Version History, Branches, Combine Work, Transfer Selected Changes, Restore.

**Exit criterion:** UI contract tests and user journeys pass; no dead or fake state.

## Phase 6 — Durability and fault qualification

**Goal:** prove behavior under Windows failure modes.

- Run fault-injection suite across all publication phases.
- Validate file replacement, sharing violations, antivirus interference and removable media.
- Validate crash and power-loss recovery on supported systems.
- Confirm blocked-state recovery is actionable.

**Exit criterion:** no silent corruption or false success under qualification failure matrix.

## Phase 7 — Scale and performance

**Goal:** make large projects predictable.

- Run recorded scale benchmarks.
- Measure save, branch switch, restore, combine, compare, preview startup and reopen.
- Address repository growth and full-snapshot scaling.
- Establish budgets and regression thresholds.

**Exit criterion:** agreed performance budgets met on reference hardware.

## Phase 8 — Activation and production qualification

**Goal:** enable only after gates pass.

- Remove or collapse the dual silent kill switches to one deliberate capability decision.
- Run full desktop end-to-end qualification with VCS enabled.
- Verify support diagnostics and documented limitations.
- Record final qualification evidence.

**Exit criterion:** all qualification criteria in section 11 pass. Activation is a product decision made on evidence, not a consequence of tests existing in source.

---

# Final conclusion

Octavius VCS is **not a prototype**. The repository, content-addressed object model, commit graph, transaction journal, recovery path, integrity verification, GC and much of the semantic merge machinery are real and deliberately engineered. The central architectural choice—Rust owns history and integrity, the editor owns live work, and TS/Tauri coordinates—is sound.

The product is not ready because the delivery layer is incomplete and unsafe in specific places:

- history is off at two independent kill switches;
- some history operations do not protect unsaved work;
- the required Transfer Selected Changes operation is absent;
- the test suite is currently red;
- media identity and dependency reproducibility are not yet strong enough to claim;
- activation, durability and scale have not been qualified together.

The correct next step is not to switch on the existing UI. It is to complete the safety contracts, finish the missing operation, make the current test suite truthful and green, and then qualify the product on the real desktop path.
