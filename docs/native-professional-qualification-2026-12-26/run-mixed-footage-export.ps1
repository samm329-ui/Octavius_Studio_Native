param(
    [string]$TargetDirectory = 'D:\octavius-tauri-target',
    [string]$GStreamerRoot = 'C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64',
    [Parameter(Mandatory=$true)][string]$Ffmpeg,
    [Parameter(Mandatory=$true)][string]$Ffprobe,
    [ValidateSet('mixed','videos','all')][string]$Mode = 'all'
)
$ErrorActionPreference = 'Stop'
$deps = Join-Path $TargetDirectory 'debug\deps'
$skia = Join-Path $TargetDirectory 'debug\build\skia-bindings-74aea713c7d56f39\out\skia'
$windows = Join-Path $env:USERPROFILE '.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\windows_x86_64_msvc-0.52.6\lib'
$output = Join-Path ([IO.Path]::GetTempPath()) ('octavius-mixed-probe-' + [guid]::NewGuid() + '.exe')
$oldPath = $env:PATH
try {
    & rustc --edition=2021 -C debuginfo=0 -L "dependency=$deps" -L "native=$GStreamerRoot\lib" `
        -L "native=$windows" -L "native=$skia" `
        --extern "ner_runtime=$deps\libner_runtime-17562d0134dd8d1e.rlib" `
        --extern "ner_protocol=$deps\libner_protocol-734d7bea687f4c24.rlib" `
        --extern "ner_snapshot=$deps\libner_snapshot-60bfce2fc7d11e8d.rlib" `
        --extern "serde_json=$deps\libserde_json-ef830afa933dc0ba.rlib" `
        --extern "tokio=$deps\libtokio-8a2f730771ee8f2b.rlib" `
        --extern "tokio_util=$deps\libtokio_util-6dd8ee50bcec0e00.rlib" `
        (Join-Path $PSScriptRoot 'verify-mixed-footage-export.rs') -o $output
    if ($LASTEXITCODE -ne 0) { throw 'Native probe compilation failed' }
    $env:PATH = (Join-Path $GStreamerRoot 'bin') + ';' + $oldPath
    & python (Join-Path $PSScriptRoot 'verify-mixed-footage-export.py') $output $Ffmpeg $Ffprobe $Mode
    if ($LASTEXITCODE -ne 0) { throw 'Mixed footage probe failed' }
} finally {
    $env:PATH = $oldPath
    Write-Output "Probe retained at $output"
}
