param(
    [string]$TargetDirectory = 'D:\octavius-tauri-target',
    [string]$GStreamerRoot = 'C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64',
    [string]$AudioLibrary = 'libner_audio-7dbfb7d09f84f97a.rlib',
    [string]$SymphoniaLibrary = 'libsymphonia-609904181247aba7.rlib',
    [Parameter(Mandatory=$true)][string]$Ffmpeg
)
$ErrorActionPreference = 'Stop'
$deps = Join-Path $TargetDirectory 'debug\deps'
$output = Join-Path ([IO.Path]::GetTempPath()) ('octavius-aac-audit-' + [guid]::NewGuid())
New-Item -ItemType Directory $output | Out-Null
$oldPath = $env:PATH
try {
    $env:PATH = (Join-Path $GStreamerRoot 'bin') + ';' + $oldPath
    $dump = Join-Path $output 'dump.exe'
    $packets = Join-Path $output 'packets.exe'
    $media = Join-Path $output 'two-streams.m4a'
    & rustc --edition=2021 -C debuginfo=0 -L "dependency=$deps" -L "native=$GStreamerRoot\lib" `
        --extern "ner_audio=$deps\$AudioLibrary" (Join-Path $PSScriptRoot 'dump-audio-decoder-stages.rs') -o $dump
    if ($LASTEXITCODE -ne 0) { throw 'Audio probe compilation failed' }
    & rustc --edition=2021 -C debuginfo=0 -L "dependency=$deps" `
        --extern "symphonia=$deps\$SymphoniaLibrary" (Join-Path $PSScriptRoot 'trace-symphonia-packets.rs') -o $packets
    if ($LASTEXITCODE -ne 0) { throw 'Packet probe compilation failed' }
    & $Ffmpeg -hide_banner -loglevel error -f lavfi -i 'anoisesrc=color=white:sample_rate=44100:duration=0.5:amplitude=0.2:seed=42' `
        -f lavfi -i 'anoisesrc=color=white:sample_rate=44100:duration=0.5:amplitude=0.2:seed=73' `
        -map 0:a -map 1:a -c:a aac $media
    if ($LASTEXITCODE -ne 0) { throw 'Fixture generation failed' }
    & $dump $media $output
    if ($LASTEXITCODE -ne 0) { throw 'Native dump failed' }
    & $packets $media
    if ($LASTEXITCODE -ne 0) { throw 'Packet trace failed' }
    & python (Join-Path $PSScriptRoot 'compare-audio-decoder-stages.py') $output
    if ($LASTEXITCODE -ne 0) { throw 'Stage comparison failed' }
    & python (Join-Path $PSScriptRoot 'trace-aac-priming.py') $media $output $Ffmpeg
    if ($LASTEXITCODE -ne 0) { throw 'Direct FFmpeg comparison failed' }
} finally {
    $env:PATH = $oldPath
    Write-Output "Evidence retained at $output"
}
