param([switch]$Preview, [switch]$MatchedPreview, [switch]$LivePreview)
$ErrorActionPreference = 'Stop'
$mode = if ($LivePreview) { '--live-preview' } elseif ($MatchedPreview) { '--matched-preview' } elseif ($Preview) { '--mixed-preview' } else { '--mixed-device' }
& python (Join-Path $PSScriptRoot 'run-isolated-tauri-ipc.py') --fenced --low-memory $mode
if ($LASTEXITCODE -ne 0) { throw 'Mixed device workload failed' }
