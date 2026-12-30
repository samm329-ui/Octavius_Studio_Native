param([string]$TargetDirectory = 'D:\octavius-tauri-target')
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$scratch = Join-Path ([IO.Path]::GetTempPath()) ('octavius-loopback-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $scratch | Out-Null
Copy-Item -LiteralPath (Join-Path $root 'rust\vendor\cpal') -Destination (Join-Path $scratch 'cpal') -Recurse
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'loopback-probe') -Destination (Join-Path $scratch 'probe') -Recurse
$manifest = Join-Path $scratch 'probe\Cargo.toml'
(Get-Content -Raw $manifest).Replace('../../../../rust/vendor/cpal', '../cpal') | Set-Content -Encoding utf8 $manifest
$env:CARGO_TARGET_DIR = $TargetDirectory
& cargo build --offline -j 1 --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { throw "Cargo build failed with exit $LASTEXITCODE" }
Write-Output "Probe built in $TargetDirectory. Scratch sources retained in $scratch"
