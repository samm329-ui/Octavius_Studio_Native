$ErrorActionPreference = 'Stop'
$Report = $PSScriptRoot
$Deps = 'D:/octavius-tauri-target/debug/deps'
$Gst = "$env:LOCALAPPDATA/Programs/gstreamer/1.0/msvc_x86_64"
$Skia = 'D:/octavius-tauri-target/debug/build/skia-bindings-74aea713c7d56f39/out/skia'
$Win = "$env:USERPROFILE/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/windows_x86_64_msvc-0.52.6/lib"
$Ffmpeg = (Resolve-Path 'apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe').Path
$Work = Join-Path ([System.IO.Path]::GetTempPath()) ('octavius-destination-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $Work | Out-Null
& rustc --edition=2021 "$Report/verify-export-destination.rs" -o "$Work/probe.exe" `
    -L "dependency=$Deps" -L "native=$Gst/lib" -L "native=$Win" -L "native=$Skia" `
    --extern "ner_runtime=$Deps/libner_runtime-17562d0134dd8d1e.rlib" `
    --extern "ner_protocol=$Deps/libner_protocol-734d7bea687f4c24.rlib" `
    --extern "ner_snapshot=$Deps/libner_snapshot-60bfce2fc7d11e8d.rlib" `
    --extern "serde_json=$Deps/libserde_json-ef830afa933dc0ba.rlib" `
    --extern "tokio=$Deps/libtokio-8a2f730771ee8f2b.rlib" `
    --extern "tokio_util=$Deps/libtokio_util-6dd8ee50bcec0e00.rlib"
if ($LASTEXITCODE -ne 0) { throw 'Probe compilation failed' }
& $Ffmpeg -v error -f lavfi -i 'testsrc2=size=320x180:rate=30:duration=1' -c:v ffv1 "$Work/source.mkv"
if ($LASTEXITCODE -ne 0) { throw 'Fixture generation failed' }
$PreviousPath = $env:PATH
try {
    $env:PATH = "$Gst/bin;$(Split-Path -Parent $Ffmpeg);$PreviousPath"
    & "$Work/probe.exe" $Work
    if ($LASTEXITCODE -ne 0) { throw 'Probe failed' }
    $Ffprobe = Join-Path (Split-Path -Parent $Ffmpeg) 'ffprobe.exe'
    & $Ffprobe -v error -show_entries 'format=format_name:format_tags=major_brand:stream=codec_name,pix_fmt' -of json "$Work/format-mov.mp4"
    if ($LASTEXITCODE -ne 0) { throw 'Output probe failed' }
} finally {
    $env:PATH = $PreviousPath
}
Write-Output "Disposable probe files retained at $Work"
