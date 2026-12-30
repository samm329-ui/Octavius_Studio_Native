param([string]$TargetDirectory = 'D:\octavius-tauri-target')
$ErrorActionPreference = 'Stop'
$deps = Join-Path $TargetDirectory 'debug\deps'
$gst = Join-Path $env:LOCALAPPDATA 'Programs\gstreamer\1.0\msvc_x86_64'
$skia = Join-Path $TargetDirectory 'debug\build\skia-bindings-74aea713c7d56f39\out\skia'
$win = Join-Path $env:USERPROFILE '.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\windows_x86_64_msvc-0.52.6\lib'
$stem = Join-Path ([IO.Path]::GetTempPath()) ('octavius-classify-' + [guid]::NewGuid())
$oldPath = $env:PATH
try {
    & rustc --edition=2021 -C debuginfo=0 -L "dependency=$deps" -L "native=$gst\lib" `
        -L "native=$win" -L "native=$skia" `
        --extern "ner_decoder=$deps\libner_decoder-d68700c7ea875666.rlib" `
        (Join-Path $PSScriptRoot 'verify-media-classification.rs') -o "$stem.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Probe compilation failed' }
    $env:PATH = (Join-Path $gst 'bin') + ';' + $oldPath
    & python (Join-Path $PSScriptRoot 'verify-media-classification.py') "$stem.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Classification probe failed' }
} finally {
    $env:PATH = $oldPath
    foreach ($file in @("$stem.exe", "$stem.pdb")) {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
}
