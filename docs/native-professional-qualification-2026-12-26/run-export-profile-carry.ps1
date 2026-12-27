param([string]$TargetDirectory = 'D:\octavius-tauri-target')
$ErrorActionPreference = 'Stop'
$deps = Join-Path $TargetDirectory 'debug\deps'
$gst = Join-Path $env:LOCALAPPDATA 'Programs\gstreamer\1.0\msvc_x86_64'
$skia = Join-Path $TargetDirectory 'debug\build\skia-bindings-74aea713c7d56f39\out\skia'
$win = Join-Path $env:USERPROFILE '.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\windows_x86_64_msvc-0.52.6\lib'
$stem = Join-Path ([IO.Path]::GetTempPath()) ('octavius-profile-carry-' + [guid]::NewGuid())
try {
    & rustc --edition=2021 -C debuginfo=0 -L "dependency=$deps" -L "native=$gst\lib" -L "native=$win" -L "native=$skia" `
        --extern "ner_muxer=$deps\libner_muxer-55b4112ec9db9ffe.rlib" `
        --extern "ner_protocol=$deps\libner_protocol-734d7bea687f4c24.rlib" `
        (Join-Path $PSScriptRoot 'verify-export-profile-carry.rs') -o "$stem.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Probe compilation failed' }
    & "$stem.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Probe failed' }
} finally {
    foreach ($file in @("$stem.exe", "$stem.pdb")) {
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
}
