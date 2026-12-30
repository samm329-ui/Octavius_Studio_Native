param([string]$TargetDirectory = 'D:\octavius-tauri-target',
      [string]$Edge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe', [switch]$Facade, [switch]$ExportControls)
$ErrorActionPreference = 'Stop'
$deps = Join-Path $TargetDirectory 'debug\deps'
$gst = Join-Path $env:LOCALAPPDATA 'Programs\gstreamer\1.0\msvc_x86_64'
$skia = Join-Path $TargetDirectory 'debug\build\skia-bindings-74aea713c7d56f39\out\skia'
$win = Join-Path $env:USERPROFILE '.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\windows_x86_64_msvc-0.52.6\lib'
$temp = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$work = Join-Path $temp ('octavius-panel-audit-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $work | Out-Null
$oldPath = $env:PATH
$oldFacade = $env:OCTAVIUS_PANEL_FACADE
$oldExport = $env:OCTAVIUS_PANEL_EXPORT
$oldExportProbe = $env:OCTAVIUS_EXPORT_PROBE
try {
    if ($Facade) { $env:OCTAVIUS_PANEL_FACADE = '1' }
    else { $env:OCTAVIUS_PANEL_FACADE = $null }
    if ($ExportControls) { $env:OCTAVIUS_PANEL_EXPORT = '1' }
    else { $env:OCTAVIUS_PANEL_EXPORT = $null }
    & rustc --edition=2021 -C debuginfo=0 -L "dependency=$deps" -L "native=$gst\lib" `
        -L "native=$win" -L "native=$skia" `
        --extern "octavius_core=$deps\liboctavius_core-16ade6cd8771e609.rlib" `
        --extern "octavius_app=$TargetDirectory\debug\liboctavius_app.rlib" `
        --extern "octavius_playback=$TargetDirectory\debug\liboctavius_playback.rlib" `
        --extern "serde_json=$deps\libserde_json-cb129fea70533c24.rlib" `
        (Join-Path $PSScriptRoot 'panel-native-bridge.rs') -o "$work\native.exe"
    if ($LASTEXITCODE -ne 0) { throw 'Native bridge compilation failed' }
    if ($ExportControls) {
        & rustc --edition=2021 -C debuginfo=0 -L "dependency=$deps" -L "native=$gst\lib" `
            -L "native=$win" -L "native=$skia" `
            --extern "ner_muxer=$deps\libner_muxer-55b4112ec9db9ffe.rlib" `
            --extern "ner_protocol=$deps\libner_protocol-734d7bea687f4c24.rlib" `
            --extern "serde_json=$deps\libserde_json-ef830afa933dc0ba.rlib" `
            (Join-Path $PSScriptRoot 'verify-mounted-export-wire.rs') -o "$work\export-probe.exe"
        if ($LASTEXITCODE -ne 0) { throw 'Export probe compilation failed' }
        $env:OCTAVIUS_EXPORT_PROBE = "$work\export-probe.exe"
    }
    & node (Join-Path $PSScriptRoot 'build-panel-harness.cjs') "$work\bundle.js"
    if ($LASTEXITCODE -ne 0) { throw 'Panel bundle failed' }
    $env:PATH = (Join-Path $gst 'bin') + ';' + $oldPath
    & node (Join-Path $PSScriptRoot 'run-panel-harness.cjs') "$work\native.exe" "$work\bundle.js" $work $Edge
    if ($LASTEXITCODE -ne 0) { throw 'Panel interaction failed' }
} finally {
    $env:PATH = $oldPath
    $env:OCTAVIUS_PANEL_FACADE = $oldFacade
    $env:OCTAVIUS_PANEL_EXPORT = $oldExport
    $env:OCTAVIUS_EXPORT_PROBE = $oldExportProbe
    $resolved = (Resolve-Path -LiteralPath $work).Path
    if ($resolved.StartsWith($temp, [StringComparison]::OrdinalIgnoreCase) -and
        (Split-Path -Leaf $resolved) -match '^octavius-panel-audit-[0-9a-f-]{36}$') {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    } else { throw 'Unexpected temporary directory path' }
}
