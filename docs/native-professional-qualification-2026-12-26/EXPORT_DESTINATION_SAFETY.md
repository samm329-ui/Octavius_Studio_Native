# Export destination and sequence safety

## Container output

**Confirmed for the tested native pipeline.** The [probe](verify-export-destination.rs)
creates a previous destination, cancels at rendering frame 10, and checks its
bytes and sibling files. The previous bytes survive and no partial or backup
files remain. A successful export replaces the sentinel. See the
[result](export-destination.log). This covers a single local filesystem and
one cancellation point. Power loss, locked files, concurrent writers and
removable or network filesystems remain unverified.

The desktop copy helper was separately extracted verbatim with the real
temporary-path implementation. It replaced an existing file and preserved an
existing directory after the tested rename failure, with no staging file left.
The [path probe](verify-desktop-export-paths.py) uses a minimal completed-job
state in place of the Tauri application. The native dialog and packaged
application were not exercised.

## Container identity at save

**Defective for explicit non-MP4 work paths.** `export_work_output` derives
MOV, WebM and MKV work paths from the submitted path extension. The desktop
worker uses that helper. `export_artifact_for_job` calls the same helper
with an empty path, which always resolves to MP4. The
[path result](desktop-export-paths.log) shows the mismatch. The save command
checks that resolved file and can fail or select an unrelated MP4 if one
exists. The production lookup was exercised with a completed-job stand-in.

**Defective for the tested default-path format combinations.** The normal UI
can submit an empty output path, including with an explicit format selection.
The worker then uses an MP4-named path. The native pipeline successfully
wrote a ProRes MOV to that path, and [independent probing](export-mov-under-mp4.json)
identified QuickTime brand `qt` and `prores` video. The file extension is
misleading. The PNG sequence failed because the path lacked a frame-number
pattern. The UI save action also supplies a fixed `exported-video.mp4` name.
The pipeline test supplies the same derived path shape directly. It does not
exercise the full desktop submission.

## Sequence cleanup

**Defective for the tested matching prefix.** The
[sequence probe](verify-sequence-cleanup.py) compiles the production listing
and removal functions verbatim. For `shot-%06d.png`, the listing included
`shot-notes.png` and `shot-000002png`. Cleanup removed both files along with
the numbered frames. The [result](sequence-cleanup.log) uses disposable
files. The desktop intends job-unique prefixes, which limits exposure.
The public runtime accepts a pattern and uses the same cleanup on failure.
Existing frames and unrelated matching names are not distinguished from
files created by the current attempt. Count validation can also include them.

The [native pipeline probe](verify-export-destination.rs) confirms that
canceling a PNG sequence at rendering frame 10 deleted both a pre-existing
numbered file and an unrelated `shot-notes.png`. The
[pipeline log](export-destination.log) records the result. The probe uses a
caller-supplied pattern in a disposable directory. Desktop job-unique staging
reduces the exposure when its naming contract holds.

## Correction and acceptance

Have the job owner record the actual typed artifact at completion, including
container, extension and sequence manifest. Resolve that recorded artifact
for saving and derive the suggested name from it. Use the selected container
to derive the worker path before rendering. For sequences, stage in a unique
job directory and publish an explicit manifest to a user-selected directory.
Delete only files owned by the attempt. Verify save and reopen for MOV,
WebM, MKV and each supported image sequence, including empty default paths,
explicit paths, cancellation, existing files and failure during publication.
Define overwrite behavior and test concurrent saves to the same destination.

## Reproduction limits

The pipeline probe links the debug `ner_runtime` rlib with SHA-256
`98F8E60D6967358B33675AAD89319079B826B47EBB4DAAA3C38B052BE4233D38`.
This matches the [current-source desktop build](CURRENT_SOURCE_BUILD.md)
artifact. The helper probes compile the current source functions directly.
The tests use the development graph, a synthetic source and a job-state
stand-in for the desktop helper. Packaged desktop save and release builds
remain unverified. The source and fixture construction are in the linked
probe files.
