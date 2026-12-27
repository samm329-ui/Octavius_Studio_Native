param([string]$TargetDirectory = 'D:\octavius-tauri-target', [switch]$Gpu)
$ErrorActionPreference = 'Stop'
$deps = Join-Path $TargetDirectory 'debug\deps'
$skia = Join-Path $TargetDirectory 'debug\build\skia-bindings-74aea713c7d56f39\out\skia'
$gst = Join-Path $env:LOCALAPPDATA 'Programs\gstreamer\1.0\msvc_x86_64'
$win = Join-Path $env:USERPROFILE '.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\windows_x86_64_msvc-0.52.6\lib'
$stem = Join-Path ([IO.Path]::GetTempPath()) ('octavius-transition-' + [guid]::NewGuid())
$oldPath = $env:PATH
$oldGpu = $env:OCTAVIUS_PROBE_GPU
try {
    & rustc --edition=2021 -C debuginfo=0 -L "dependency=$deps" -L "native=$gst\lib" `
        -L "native=$win" -L "native=$skia" `
        --extern "octavius_core=$deps\liboctavius_core-16ade6cd8771e609.rlib" `
        --extern "octavius_app=$TargetDirectory\debug\liboctavius_app.rlib" `
        --extern "octavius_playback=$TargetDirectory\debug\liboctavius_playback.rlib" `
        --extern "serde_json=$deps\libserde_json-cb129fea70533c24.rlib" `
        --extern "ner_decoder=$deps\libner_decoder-308eea59d5c97c0c.rlib" `
        --extern "anyhow=$deps\libanyhow-5bb71460f4dedeb0.rlib" `
        --extern "ner_gpu=$deps\libner_gpu-68e26d108a7c6648.rlib" `
        (Join-Path $PSScriptRoot 'verify-transition-roundtrip.rs') -o "$stem.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Probe compilation failed' }
    $env:PATH = (Join-Path $gst 'bin') + ';' + $oldPath
    if ($Gpu) { $env:OCTAVIUS_PROBE_GPU = '1' } else { $env:OCTAVIUS_PROBE_GPU = $null }
    & "$stem.exe" "$stem.octavius"
    if ($LASTEXITCODE -ne 0) { throw 'Transition probe failed' }
} finally {
    $env:PATH = $oldPath
    $env:OCTAVIUS_PROBE_GPU = $oldGpu
    foreach ($file in @("$stem.exe", "$stem.pdb", "$stem.octavius")) {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
}
