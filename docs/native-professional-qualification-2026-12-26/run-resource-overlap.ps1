param([string]$TargetDirectory = 'D:\octavius-tauri-target',
      [string]$Ffmpeg = 'C:\ffmpeg\ffmpeg-8.1.2-essentials_build\bin\ffmpeg.exe',
      [string]$Ffprobe = 'C:\ffmpeg\ffmpeg-8.1.2-essentials_build\bin\ffprobe.exe', [switch]$Mixed)
$ErrorActionPreference = 'Stop'
$deps = Join-Path $TargetDirectory 'debug\deps'
$gst = Join-Path $env:LOCALAPPDATA 'Programs\gstreamer\1.0\msvc_x86_64'
$skia = Join-Path $TargetDirectory 'debug\build\skia-bindings-74aea713c7d56f39\out\skia'
$win = Join-Path $env:USERPROFILE '.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\windows_x86_64_msvc-0.52.6\lib'
$stem = Join-Path ([IO.Path]::GetTempPath()) ('octavius-resource-' + [guid]::NewGuid())
$oldPath = $env:PATH
$oldProfile = $env:OCTAVIUS_EXPORT_PROFILE
try {
    & rustc --edition=2021 -C debuginfo=0 -L "dependency=$deps" -L "native=$gst\lib" `
        -L "native=$win" -L "native=$skia" `
        --extern "ner_runtime=$deps\libner_runtime-17562d0134dd8d1e.rlib" `
        --extern "ner_protocol=$deps\libner_protocol-734d7bea687f4c24.rlib" `
        --extern "ner_snapshot=$deps\libner_snapshot-60bfce2fc7d11e8d.rlib" `
        --extern "ner_audio=$deps\libner_audio-9b9c65880422171c.rlib" `
        --extern "serde_json=$deps\libserde_json-ef830afa933dc0ba.rlib" `
        --extern "tokio=$deps\libtokio-8a2f730771ee8f2b.rlib" `
        --extern "tokio_util=$deps\libtokio_util-6dd8ee50bcec0e00.rlib" `
        (Join-Path $PSScriptRoot 'verify-resource-overlap.rs') -o "$stem.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Probe compilation failed' }
    $env:PATH = (Join-Path $gst 'bin') + ';' + $oldPath
    $env:OCTAVIUS_EXPORT_PROFILE = '1'
    $extra = @()
    if ($Mixed) { $extra += '--mixed' }
    & python (Join-Path $PSScriptRoot 'verify-resource-overlap.py') "$stem.exe" $Ffmpeg $Ffprobe @extra
    if ($LASTEXITCODE -ne 0) { throw 'Resource overlap probe failed' }
} finally {
    $env:PATH = $oldPath
    $env:OCTAVIUS_EXPORT_PROFILE = $oldProfile
    foreach ($file in @("$stem.exe", "$stem.pdb")) {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
}
