param([string]$TargetDirectory = 'D:\octavius-tauri-target',
      [string]$Ffmpeg = 'C:\ffmpeg\ffmpeg-8.1.2-essentials_build\bin\ffmpeg.exe', [switch]$Rgb, [switch]$Single, [switch]$Quality, [switch]$Mixed, [switch]$DecodeOnly, [switch]$TenBit)
$ErrorActionPreference = 'Stop'
$deps = Join-Path $TargetDirectory 'debug\deps'
$gst = Join-Path $env:LOCALAPPDATA 'Programs\gstreamer\1.0\msvc_x86_64'
$skia = Join-Path $TargetDirectory 'debug\build\skia-bindings-74aea713c7d56f39\out\skia'
$win = Join-Path $env:USERPROFILE '.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\windows_x86_64_msvc-0.52.6\lib'
$stem = Join-Path ([IO.Path]::GetTempPath()) ('octavius-dissolve-export-' + [guid]::NewGuid())
$oldPath = $env:PATH
$oldProfile = $env:OCTAVIUS_EXPORT_PROFILE
$oldSingle = $env:OCTAVIUS_DISSOLVE_SINGLE
$oldQuality = $env:OCTAVIUS_DISSOLVE_QUALITY
$oldDecodeOnly = $env:OCTAVIUS_DISSOLVE_DECODE_ONLY
try {
    & rustc --edition=2021 -C debuginfo=0 -L "dependency=$deps" -L "native=$gst\lib" `
        -L "native=$win" -L "native=$skia" `
        --extern "ner_runtime=$deps\libner_runtime-17562d0134dd8d1e.rlib" `
        --extern "ner_protocol=$deps\libner_protocol-734d7bea687f4c24.rlib" `
        --extern "ner_snapshot=$deps\libner_snapshot-60bfce2fc7d11e8d.rlib" `
        --extern "ner_decoder=$deps\libner_decoder-d68700c7ea875666.rlib" `
        --extern "ner_evaluation=$deps\libner_evaluation-90af0caa7b5f343f.rlib" `
        --extern "ner_renderer=$deps\libner_renderer-50a8fb8716c0d28c.rlib" `
        --extern "serde_json=$deps\libserde_json-ef830afa933dc0ba.rlib" `
        --extern "tokio=$deps\libtokio-8a2f730771ee8f2b.rlib" `
        --extern "tokio_util=$deps\libtokio_util-6dd8ee50bcec0e00.rlib" `
        (Join-Path $PSScriptRoot 'verify-dissolve-export.rs') -o "$stem.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Probe compilation failed' }
    $env:PATH = (Join-Path $gst 'bin') + ';' + $oldPath
    $env:OCTAVIUS_EXPORT_PROFILE = '1'
    if ($Single) { $env:OCTAVIUS_DISSOLVE_SINGLE = '1' } else { $env:OCTAVIUS_DISSOLVE_SINGLE = $null }
    if ($Quality) { $env:OCTAVIUS_DISSOLVE_QUALITY = '1' } else { $env:OCTAVIUS_DISSOLVE_QUALITY = $null }
    $extra = @()
    if ($Rgb) { $extra += '--rgb' }
    if ($Single) { $extra += '--single' }
    if ($Mixed) { $extra += '--mixed' }
    if ($TenBit) { $extra += '--ten-bit' }
    if ($DecodeOnly) { $extra += '--decode-only'; $env:OCTAVIUS_DISSOLVE_DECODE_ONLY = '1' }
    else { $env:OCTAVIUS_DISSOLVE_DECODE_ONLY = $null }
    & python (Join-Path $PSScriptRoot 'verify-dissolve-export.py') "$stem.exe" $Ffmpeg @extra
    if ($LASTEXITCODE -ne 0) { throw 'Export comparison failed' }
} finally {
    $env:PATH = $oldPath
    $env:OCTAVIUS_EXPORT_PROFILE = $oldProfile
    $env:OCTAVIUS_DISSOLVE_SINGLE = $oldSingle
    $env:OCTAVIUS_DISSOLVE_QUALITY = $oldQuality
    $env:OCTAVIUS_DISSOLVE_DECODE_ONLY = $oldDecodeOnly
    foreach ($file in @("$stem.exe", "$stem.pdb")) {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
}
