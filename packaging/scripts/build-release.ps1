param(
    [string]$Configuration = "release",
    [string]$Version = "0.2.0",
    [string]$MaskBundle,
    [string]$GStreamerCandidate,
    # F-04: explicit ZIP-only mode. Without this switch a release MUST
    # produce both the portable ZIP (with FFmpeg/FFprobe bundled) and the
    # MSI; missing tools fail the build instead of silently downgrading.
    [switch]$SkipMsi
)

$ErrorActionPreference = "Stop"

# ── F-04 helpers (unit-testable via dot-sourcing; see build-release.Tests.ps1) ──

function Assert-RequiredFile {
    param([string]$Path, [string]$Label)
    if (-not (Test-Path $Path)) { throw "required artifact missing: $Label ($Path)" }
    if ((Get-Item $Path).Length -eq 0) { throw "required artifact is empty: $Label ($Path)" }
}

function Resolve-RequiredCommand {
    param([string]$Name, [string]$Label)
    $cmd = Get-Command $Name -ErrorAction SilentlyContinue
    if (-not $cmd) {
        throw "required release tool not found on PATH: $Name ($Label). Install it or add its directory to PATH, then rerun."
    }
    return $cmd.Source
}

function Assert-WixTools {
    param($Candle, $Light)
    if (-not $Candle -or -not $Light) {
        throw "WiX v3 (candle.exe/light.exe) is required for the MSI release artifact but was not found on PATH. Install WiX Toolset v3.11+ or pass -SkipMsi for an explicit ZIP-only release."
    }
}

function Get-ReleaseMode {
    param([switch]$SkipMsi)
    if ($SkipMsi) { return "ZIP-only (MSI skipped by explicit -SkipMsi)" }
    return "full (ZIP + MSI)"
}

function Assert-ZipContains {
    param([string]$ZipPath, [string[]]$Entries)
    Assert-RequiredFile $ZipPath "release ZIP"
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [System.IO.Compression.ZipFile]::OpenRead($ZipPath)
    try {
        $names = @($zip.Entries | ForEach-Object { $_.FullName })
        foreach ($entry in $Entries) {
            if ($names -notcontains $entry) {
                throw "release ZIP $ZipPath is missing required entry '$entry' (contains: $($names -join ', '))"
            }
        }
    } finally {
        $zip.Dispose()
    }
}

function Invoke-ReleaseBuild {
    param(
        [string]$Configuration = "release",
        [string]$Version = "0.2.0",
        [string]$MaskBundle,
        [string]$GStreamerCandidate,
        [switch]$SkipMsi
    )

$Root = (Resolve-Path "$PSScriptRoot\..\..").Path
$OutDir = Join-Path $Root "dist"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

Write-Host "=== Octavius Studio Native - Release Build $Version ($Configuration) ===" -ForegroundColor Cyan
Write-Host "Release mode: $(Get-ReleaseMode -SkipMsi:$SkipMsi)" -ForegroundColor Cyan

# 0. F-04 preflight: mandatory tools resolve BEFORE the expensive Cargo build,
# so a missing dependency fails fast and clearly instead of warning through.
Write-Host "[0/6] Preflight: resolving required release tools..." -ForegroundColor Yellow
$Ffmpeg  = Resolve-RequiredCommand "ffmpeg"  "FFmpeg is bundled in every release ZIP/MSI"
$Ffprobe = Resolve-RequiredCommand "ffprobe" "FFprobe is bundled in every release ZIP/MSI"
Write-Host "  Found ffmpeg:  $Ffmpeg"
Write-Host "  Found ffprobe: $Ffprobe"
if (-not $SkipMsi) {
    Assert-WixTools (Get-Command candle.exe -ErrorAction SilentlyContinue) (Get-Command light.exe -ErrorAction SilentlyContinue)
    # PRG-04: heat harvests the full staged runtime (DLLs, gstreamer-runtime\,
    # browser\) into the MSI; without it the installed app cannot launch.
    if (-not (Get-Command heat.exe -ErrorAction SilentlyContinue)) {
        throw "WiX heat.exe is required to harvest runtime dependencies into the MSI but was not found on PATH."
    }
    Write-Host "  Found WiX v3: candle.exe + light.exe + heat.exe"
}

# 1. Build desktop binary. The Cargo manifest lives in src-tauri and the bin
# target is octavius-tauri-shell (the shipped file is renamed on staging).
Write-Host "[1/6] Building OctaviusStudio.exe ($Configuration)..." -ForegroundColor Yellow
$TauriDir = Join-Path $Root "apps\desktop\src-tauri"
$Manifest = Join-Path $TauriDir "Cargo.toml"
if ($env:CARGO_TARGET_DIR) {
    $TargetDir = $env:CARGO_TARGET_DIR
} else {
    $TargetDir = Join-Path $TauriDir "target"
}
$ProfileDir = if ($Configuration -eq "release") { "release" } else { "debug" }
if ($Configuration -eq "release") {
    cargo build --release --manifest-path $Manifest --bin octavius-tauri-shell --features tauri/custom-protocol
} else {
    cargo build --manifest-path $Manifest --bin octavius-tauri-shell
}
if ($LASTEXITCODE -ne 0) { throw "cargo build failed ($LASTEXITCODE)" }
$Exe = Join-Path $TargetDir "$ProfileDir\octavius-tauri-shell.exe"
if (-not (Test-Path $Exe)) { throw "Build failed - $Exe not found" }
Copy-Item $Exe -Destination (Join-Path $OutDir "OctaviusStudio.exe") -Force
Write-Host "  OK: $Exe -> dist\OctaviusStudio.exe" -ForegroundColor Green

# 2. Stage FFmpeg/FFprobe (resolved and required in preflight step 0).
Write-Host "[2/6] Staging FFmpeg..." -ForegroundColor Yellow
Assert-RequiredFile $Ffmpeg "ffmpeg executable"
Assert-RequiredFile $Ffprobe "ffprobe executable"

# 2b. Stage the GStreamer runtime. It is MANDATORY: GStreamer is the only
# video decoder in the program-monitor preview path and there is no FFmpeg
# fallback. A clean machine must not need a globally installed SDK.
Write-Host "[2b/6] Staging GStreamer runtime (required)..." -ForegroundColor Yellow
if ($GStreamerCandidate) {
    $GstStage = (Resolve-Path -LiteralPath $GStreamerCandidate).Path
    $Audit = Join-Path $Root 'tools\audit_gstreamer_audio_dependencies.py'
    $AuditReport = Join-Path $OutDir 'gstreamer-candidate-audit.json'
    python $Audit --runtime $GstStage --output $AuditReport --static-only --require-clean-package
    if ($LASTEXITCODE -ne 0) { throw 'GStreamer candidate failed the clean runtime audit' }
    Write-Host "  Using explicit candidate: $GstStage"
} else {
$GstRoot = $env:GSTREAMER_ROOT_X86_64
if (-not $GstRoot) {
    $GstRoot = 'C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64'
}
if (-not (Test-Path (Join-Path $GstRoot 'bin\gstreamer-1.0-0.dll'))) {
    throw "GStreamer SDK not found at $GstRoot - the preview decoder is GStreamer-only"
}
$GstStage = Join-Path $TauriDir "gstreamer-runtime"
foreach ($sub in @('bin', 'lib\gstreamer-1.0', 'libexec\gstreamer-1.0')) {
    $src = Join-Path $GstRoot $sub
    $dst = Join-Path $GstStage $sub
    if (-not (Test-Path $src)) { throw "GStreamer SDK incomplete: missing $src" }
    New-Item -ItemType Directory -Force -Path $dst | Out-Null
    Copy-Item (Join-Path $src '*') -Destination $dst -Recurse -Force
}
$GstRequired = @(
    'bin\gstreamer-1.0-0.dll',
    'lib\gstreamer-1.0\gstcoreelements.dll',
    'lib\gstreamer-1.0\gstplayback.dll',
    'lib\gstreamer-1.0\gstapp.dll',
    'lib\gstreamer-1.0\gstvideoconvertscale.dll',
    'libexec\gstreamer-1.0\gst-plugin-scanner.exe'
)
foreach ($rel in $GstRequired) {
    if (-not (Test-Path (Join-Path $GstStage $rel))) {
        throw "staged GStreamer runtime is incomplete: missing $rel"
    }
}
Write-Host "  OK: GStreamer runtime staged from $GstRoot" -ForegroundColor Green
}

# 3. Create portable ZIP
Write-Host "[3/6] Creating portable ZIP..." -ForegroundColor Yellow
$StageDir = Join-Path $OutDir "OctaviusStudio-$Version-windows-x64"
if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
Copy-Item $Exe -Destination (Join-Path $StageDir "OctaviusStudio.exe")
Copy-Item $Ffmpeg  -Destination $StageDir
Copy-Item $Ffprobe -Destination $StageDir
Assert-RequiredFile (Join-Path $StageDir "OctaviusStudio.exe") "staged application executable"
Assert-RequiredFile (Join-Path $StageDir (Split-Path $Ffmpeg -Leaf)) "staged ffmpeg executable"
Assert-RequiredFile (Join-Path $StageDir (Split-Path $Ffprobe -Leaf)) "staged ffprobe executable"
if (-not $GStreamerCandidate) { $GstStage = Join-Path $TauriDir "gstreamer-runtime" }
if (-not (Test-Path (Join-Path $GstStage 'bin\gstreamer-1.0-0.dll'))) {
    throw "staged GStreamer runtime missing before ZIP packaging: $GstStage"
}
Copy-Item $GstStage -Destination (Join-Path $StageDir 'gstreamer-runtime') -Recurse -Force
# Windows resolves the executable's static GStreamer DLL imports before main.
# Co-locate the runtime DLLs with the executable so a clean machine does not
# need a globally installed SDK or a modified PATH.
Get-ChildItem (Join-Path $GstStage 'bin') -Filter '*.dll' | ForEach-Object {
    Copy-Item $_.FullName -Destination $StageDir -Force
}
# ONNX Runtime and DirectML are loaded from beside the executable. The build
# script has already verified the manifest and all redistributable hashes.
$OnnxStage = Join-Path $TauriDir 'onnx-runtime'
New-Item -ItemType Directory -Force -Path (Join-Path $StageDir 'onnx-runtime') | Out-Null
foreach ($dll in @('onnxruntime.dll', 'DirectML.dll')) {
    Assert-RequiredFile (Join-Path $OnnxStage $dll) "pinned inference runtime"
    Copy-Item (Join-Path $OnnxStage $dll) -Destination (Join-Path $StageDir 'onnx-runtime')
}
Copy-Item (Join-Path $OnnxStage 'licenses') -Destination (Join-Path $StageDir 'onnx-runtime') -Recurse
if ($MaskBundle) {
    $MaskVerifier = Join-Path $Root 'docs/native-professional-qualification-2026-12-26/mask_bundle.py'
    & python -c "import runpy,sys; runpy.run_path(sys.argv[1])['verify_mask_bundle'](sys.argv[2])" $MaskVerifier $MaskBundle
    if ($LASTEXITCODE -ne 0) { throw "Pinned mask bundle verification failed" }
    $MaskStage = Join-Path $StageDir 'models/masks/sam2.1-tiny-video-onnx'
    New-Item -ItemType Directory -Force -Path $MaskStage | Out-Null
    foreach ($file in @('vision_encoder.onnx', 'mask_decoder.onnx', 'memory_encoder.onnx', 'memory_attention.onnx', 'pointer_tpos.onnx', 'constants.json')) {
        Copy-Item (Join-Path $MaskBundle $file) -Destination $MaskStage
    }
} else {
    Write-Warning 'Neural mask weights are not included. Supply -MaskBundle for a neural-enabled release.'
}
$Readme = Join-Path $Root "docs\release\README.txt"
if (Test-Path $Readme) { Copy-Item $Readme -Destination $StageDir }

# The pinned Chromium browser runtime must ship inside the product. It is an
# internal runtime of Octavius Studio, not a second application: no Start Menu
# entry, no second taskbar icon, no shortcut. The build FAILS if it is
# incomplete or unpinned — a release whose browser is missing is a release
# whose entire Agent X browser feature is dead.
$BrowserRuntime = Join-Path $Root "apps\desktop\src-tauri\browser-runtime"
$BrowserManifest = Join-Path $BrowserRuntime "manifest.json"
if (-not (Test-Path $BrowserManifest)) {
    throw "browser runtime manifest missing: $BrowserManifest"
}
$Manifest = Get-Content $BrowserManifest -Raw | ConvertFrom-Json
foreach ($field in @("version", "chromiumVersion", "executable", "sha256", "license")) {
    $value = $Manifest.browser.$field
    if ([string]::IsNullOrWhiteSpace($value) -or $value -eq "REPLACE_ME") {
        throw "browser runtime manifest is not pinned: browser.$field is '$value'"
    }
}
foreach ($required in $Manifest.requiredFiles) {
    $path = Join-Path $BrowserRuntime $required
    if (-not (Test-Path $path)) {
        throw "browser runtime is incomplete: missing $required under apps\desktop\src-tauri\browser-runtime"
    }
}
$BrowserStage = Join-Path $StageDir "browser"
New-Item -ItemType Directory -Force -Path $BrowserStage | Out-Null
Get-ChildItem $BrowserRuntime | Where-Object { $_.Name -ne "manifest.json" -and $_.Name -ne "README.txt" } | ForEach-Object {
    Copy-Item $_.FullName -Destination $BrowserStage -Recurse
}
Copy-Item $BrowserManifest -Destination $BrowserStage
Write-Host "  OK: browser runtime $($Manifest.browser.product) $($Manifest.browser.version) staged" -ForegroundColor Green
$ZipPath = Join-Path $OutDir "OctaviusStudio-$Version-windows-x64.zip"
if (Test-Path $ZipPath) { Remove-Item -Force $ZipPath }
Compress-Archive -Path "$StageDir\*" -DestinationPath $ZipPath -Force
if ($LASTEXITCODE -ne 0) { throw "ZIP creation failed ($LASTEXITCODE): $ZipPath" }
# F-04 post-packaging validation: prove the shipped ZIP actually contains the
# executable and both bundled media tools — staging intent is not evidence.
Assert-ZipContains $ZipPath @(
    "OctaviusStudio.exe",
    (Split-Path $Ffmpeg -Leaf),
    (Split-Path $Ffprobe -Leaf)
)
Write-Host "  OK: $ZipPath" -ForegroundColor Green

# 4. MSI (requires WiX v3 candle/light). F-04: the MSI is a mandatory release
# artifact unless the caller explicitly passes -SkipMsi. Missing WiX fails
# the release in preflight; it never silently downgrades to ZIP-only here.
Write-Host "[4/6] Building MSI (requires WiX v3)..." -ForegroundColor Yellow
$WixProduct = Join-Path $Root "packaging\wix\Product.wxs"
$MsiPath = Join-Path $OutDir "OctaviusStudio-$Version-windows-x64.msi"
if ($SkipMsi) {
    Write-Host "  SKIP (explicit -SkipMsi): ZIP-only release, no MSI will be produced." -ForegroundColor Yellow
} else {
    $candle = (Get-Command candle.exe -ErrorAction SilentlyContinue)
    $light  = (Get-Command light.exe  -ErrorAction SilentlyContinue)
    $heat   = (Get-Command heat.exe -ErrorAction SilentlyContinue)
    Assert-WixTools $candle $light
    if (-not $heat) { throw "WiX heat.exe is required to harvest runtime dependencies into the MSI but was not found on PATH." }
    if (Test-Path $MsiPath) { Remove-Item -Force $MsiPath }
    $WixOut = Join-Path $OutDir "wixobj"
    New-Item -ItemType Directory -Force -Path $WixOut | Out-Null
    # PRG-04: harvest the complete staged runtime layout (co-located DLLs,
    # gstreamer-runtime\, browser\) into PackageFiles. The XSL filter drops
    # the three files Product.wxs declares explicitly (no duplicates).
    $HarvestWxs = Join-Path $WixOut "Harvest.wxs"
    & $heat.Source dir $StageDir -out $HarvestWxs -cg PackageFiles -dr INSTALLFOLDER `
        -srd -sreg -ag -var var.SourceDir -nologo `
        -t (Join-Path $Root "packaging\wix\harvest-filter.xsl")
    if ($LASTEXITCODE -ne 0) { throw "heat.exe harvest failed ($LASTEXITCODE)" }
    & $candle.Source $WixProduct $HarvestWxs -o "$WixOut\" `
        "-dSourceDir=$StageDir" "-dProductVersion=$Version"
    if ($LASTEXITCODE -ne 0) { throw "candle.exe failed ($LASTEXITCODE)" }
    & $light.Source (Join-Path $WixOut "Product.wixobj") (Join-Path $WixOut "Harvest.wixobj") -o $MsiPath -ext WixUIExtension -cultures:en-us `
        -sice:ICE08 2> $null
    if ($LASTEXITCODE -ne 0) { throw "light.exe failed ($LASTEXITCODE)" }
    Assert-RequiredFile $MsiPath "MSI artifact"
    Write-Host "  OK: $MsiPath" -ForegroundColor Green
}

# 5. Version info & checksums
Write-Host "[5/6] Writing version info + SHA256SUMS..." -ForegroundColor Yellow
$Commit = (git -C $Root rev-parse --short HEAD 2>$null); if (-not $Commit) { $Commit = "unknown" }
$ExeHash    = (Get-FileHash $Exe -Algorithm SHA256).Hash
$ZipHash    = (Get-FileHash $ZipPath -Algorithm SHA256).Hash
$FfmpegHash = (Get-FileHash $Ffmpeg  -Algorithm SHA256).Hash
$FfprobeHash= (Get-FileHash $Ffprobe -Algorithm SHA256).Hash
$MsiStatus  = if ($SkipMsi) { "(skipped by explicit -SkipMsi)" } else { (Get-FileHash $MsiPath -Algorithm SHA256).Hash }

@"
Octavius Studio Native $Version
Build:    $Configuration
Mode:     $(Get-ReleaseMode -SkipMsi:$SkipMsi)
Date:     $(Get-Date -Format "yyyy-MM-dd HH:mm:ss")
Commit:   $Commit
Exe:      OctaviusStudio.exe
Exe SHA256:      $ExeHash
ZIP SHA256:      $ZipHash
MSI SHA256:      $MsiStatus
FFmpeg SHA256:   $FfmpegHash
FFprobe SHA256:  $FfprobeHash
"@ | Set-Content (Join-Path $OutDir "VERSION.txt") -Encoding UTF8

# Fresh (overwrite, never append) standard two-space SHA256SUMS for every shipped artifact.
$s = @()
$s += "$ExeHash     OctaviusStudio.exe"
$s += "$ZipHash     $(Split-Path $ZipPath -Leaf)"
$s += "$FfmpegHash     ffmpeg.exe"
$s += "$FfprobeHash     ffprobe.exe"
if (-not $SkipMsi) { $s += "$MsiStatus     $(Split-Path $MsiPath -Leaf)" }
$s | Set-Content (Join-Path $OutDir "SHA256SUMS.txt") -Encoding UTF8
Write-Host "  OK: VERSION.txt + SHA256SUMS.txt" -ForegroundColor Green

# 6. Final validation + summary (F-04: artifacts are proven, not assumed).
Write-Host "[6/6] Validating artifacts in $OutDir" -ForegroundColor Cyan
Assert-RequiredFile (Join-Path $OutDir "OctaviusStudio.exe") "portable executable"
Assert-RequiredFile $ZipPath "release ZIP"
Assert-ZipContains $ZipPath @(
    "OctaviusStudio.exe",
    (Split-Path $Ffmpeg -Leaf),
    (Split-Path $Ffprobe -Leaf)
)
if (-not $SkipMsi) { Assert-RequiredFile $MsiPath "MSI artifact" }
Write-Host "  ZIP artifact: $ZipPath ($((Get-Item $ZipPath).Length) bytes)" -ForegroundColor Green
if ($SkipMsi) {
    Write-Host "  MSI artifact: SKIPPED by explicit -SkipMsi (ZIP-only release)" -ForegroundColor Yellow
} else {
    Write-Host "  MSI artifact: $MsiPath ($((Get-Item $MsiPath).Length) bytes)" -ForegroundColor Green
}
Write-Host "  ffmpeg bundled from: $Ffmpeg"
Write-Host "  ffprobe bundled from: $Ffprobe"
Get-ChildItem $OutDir | Where-Object { -not $_.PSIsContainer } | Format-Table Name, Length, LastWriteTime -AutoSize
Write-Host "=== Release complete: $(Get-ReleaseMode -SkipMsi:$SkipMsi) ===" -ForegroundColor Green
}

# Entry point: dot-sourcing defines the helpers without running a release
# (used by build-release.Tests.ps1); direct execution runs the build.
if ($MyInvocation.InvocationName -ne '.') {
    Invoke-ReleaseBuild -Configuration $Configuration -Version $Version -MaskBundle $MaskBundle -GStreamerCandidate $GStreamerCandidate -SkipMsi:$SkipMsi
}
