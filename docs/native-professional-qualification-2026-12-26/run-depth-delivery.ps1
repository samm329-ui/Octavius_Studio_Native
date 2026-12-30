param([string]$TargetDirectory='D:/octavius-tauri-target', [switch]$EditParity, [switch]$EditDelivery, [switch]$CodecDelivery)
$ErrorActionPreference='Stop'
$Deps=Join-Path $TargetDirectory 'debug/deps'
$Gst="$env:LOCALAPPDATA/Programs/gstreamer/1.0/msvc_x86_64"
$Skia="$TargetDirectory/debug/build/skia-bindings-74aea713c7d56f39/out/skia"
$Win="$env:USERPROFILE/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/windows_x86_64_msvc-0.52.6/lib"
$Work=Join-Path ([IO.Path]::GetTempPath()) ('octavius-depth-'+[guid]::NewGuid())
New-Item -ItemType Directory $Work | Out-Null
$Ffmpeg=(Resolve-Path 'apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe').Path
$Ffprobe=(Resolve-Path 'apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffprobe.exe').Path
$OldPath=$env:PATH
$Probe=if ($EditDelivery -or $CodecDelivery) { 'verify-edit-delivery.rs' } elseif ($EditParity) { 'verify-edit-format-parity.rs' } else { 'verify-depth-delivery.rs' }
try {
    & rustc --edition=2021 -C debuginfo=0 -L "dependency=$Deps" -L "native=$Gst/lib" -L "native=$Win" -L "native=$Skia" `
      --extern "ner_runtime=$Deps/libner_runtime-17562d0134dd8d1e.rlib" `
      --extern "ner_protocol=$Deps/libner_protocol-734d7bea687f4c24.rlib" `
      --extern "ner_snapshot=$Deps/libner_snapshot-60bfce2fc7d11e8d.rlib" `
      --extern "ner_decoder=$Deps/libner_decoder-d68700c7ea875666.rlib" `
      --extern "ner_evaluation=$Deps/libner_evaluation-90af0caa7b5f343f.rlib" `
      --extern "ner_renderer=$Deps/libner_renderer-50a8fb8716c0d28c.rlib" `
      --extern "anyhow=$Deps/libanyhow-3c9050fbcaf34c8f.rlib" `
      --extern "serde_json=$Deps/libserde_json-ef830afa933dc0ba.rlib" `
      --extern "tokio=$Deps/libtokio-8a2f730771ee8f2b.rlib" `
      --extern "tokio_util=$Deps/libtokio_util-6dd8ee50bcec0e00.rlib" `
      "$PSScriptRoot/$Probe" -o "$Work/probe.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Probe compilation failed' }
    $env:PATH="$Gst/bin;$(Split-Path -Parent $Ffmpeg);$OldPath"
    if ($CodecDelivery) {
        & python "$PSScriptRoot/verify-codec-edit-delivery.py" "$Work/probe.exe" $Ffmpeg $Ffprobe
    } elseif ($EditDelivery) {
        & python "$PSScriptRoot/verify-edit-format-parity.py" "$Work/probe.exe" $Ffmpeg delivery
    } elseif ($EditParity) {
        & python "$PSScriptRoot/verify-edit-format-parity.py" "$Work/probe.exe" $Ffmpeg
    } else {
        & python "$PSScriptRoot/verify-depth-delivery.py" "$Work/probe.exe" $Ffmpeg $Ffprobe
    }
    if ($LASTEXITCODE -ne 0) { throw 'Delivery probe failed' }
} finally {
    $env:PATH=$OldPath
    Write-Output "Probe binary retained at $Work"
}
