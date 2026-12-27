param([string]$TargetDirectory='D:/octavius-tauri-target',[switch]$Video,[switch]$Delivery,[switch]$Qtrle)
$ErrorActionPreference='Stop'
$Deps=Join-Path $TargetDirectory 'debug/deps'
$Gst="$env:LOCALAPPDATA/Programs/gstreamer/1.0/msvc_x86_64"
$Skia=Join-Path $TargetDirectory 'debug/build/skia-bindings-74aea713c7d56f39/out/skia'
$Win="$env:USERPROFILE/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/windows_x86_64_msvc-0.52.6/lib"
$Work=Join-Path ([IO.Path]::GetTempPath()) ('octavius-alpha-'+[guid]::NewGuid())
New-Item -ItemType Directory $Work | Out-Null
$Common=@('--edition=2021','-C','debuginfo=0','-L',"dependency=$Deps",'-L',"native=$Gst/lib",'-L',"native=$Win",'-L',"native=$Skia")
$Monitor=@('--extern',"octavius_core=$Deps/liboctavius_core-16ade6cd8771e609.rlib",'--extern',"octavius_playback=$TargetDirectory/debug/liboctavius_playback.rlib",'--extern',"serde_json=$Deps/libserde_json-cb129fea70533c24.rlib",'--extern',"ner_decoder=$Deps/libner_decoder-308eea59d5c97c0c.rlib")
& rustc @Common @Monitor "$PSScriptRoot/verify-alpha-composition.rs" -o "$Work/monitor.exe"
if ($LASTEXITCODE -ne 0) { throw 'Monitor probe compilation failed' }
$Export=@('--extern',"ner_runtime=$Deps/libner_runtime-17562d0134dd8d1e.rlib",'--extern',"ner_protocol=$Deps/libner_protocol-734d7bea687f4c24.rlib",'--extern',"ner_snapshot=$Deps/libner_snapshot-60bfce2fc7d11e8d.rlib",'--extern',"ner_decoder=$Deps/libner_decoder-d68700c7ea875666.rlib",'--extern',"ner_evaluation=$Deps/libner_evaluation-90af0caa7b5f343f.rlib",'--extern',"ner_renderer=$Deps/libner_renderer-50a8fb8716c0d28c.rlib",'--extern',"serde_json=$Deps/libserde_json-ef830afa933dc0ba.rlib",'--extern',"tokio=$Deps/libtokio-8a2f730771ee8f2b.rlib",'--extern',"tokio_util=$Deps/libtokio_util-6dd8ee50bcec0e00.rlib")
& rustc @Common @Export "$PSScriptRoot/verify-alpha-export.rs" -o "$Work/export.exe"
if ($LASTEXITCODE -ne 0) { throw 'Export probe compilation failed' }
$Ffmpeg=(Resolve-Path 'apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe').Path
$PreviousPath=$env:PATH
try {
    $env:PATH="$Gst/bin;$(Split-Path -Parent $Ffmpeg);$PreviousPath"
    & python "$PSScriptRoot/verify-alpha-composition.py" "$Work/monitor.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Monitor comparison failed' }
    $Extra=@()
    if ($Video) { $Extra += '--video' }
    if ($Delivery) { $Extra += '--delivery' }
    if ($Qtrle) { $Extra += '--qtrle' }
    & python "$PSScriptRoot/verify-alpha-export.py" "$Work/export.exe" $Ffmpeg @Extra
    if ($LASTEXITCODE -ne 0) { throw 'Export comparison failed' }
} finally { $env:PATH=$PreviousPath }
Write-Output "Probe binaries retained at $Work"
