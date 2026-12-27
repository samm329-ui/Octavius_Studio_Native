param([string]$Ffmpeg = 'apps/desktop/src-tauri/ffmpeg-9.0.2-essentials_build/bin/ffmpeg.exe')
$ErrorActionPreference = 'Continue'
$common = @('-hide_banner','-v','error','-f','lavfi','-i','color=red:size=64x64:rate=24',
    '-frames:v','1','-c:v','libx265','-pix_fmt','yuv420p10le','-x265-params','pools=1:frame-threads=1')
& $Ffmpeg @common '-profile:v' 'High' '-level' '4.2' '-f' 'null' '-'
$invalid = $LASTEXITCODE
& $Ffmpeg @common '-profile:v' 'main10' '-level' '4.2' '-f' 'null' '-'
$valid = $LASTEXITCODE
Write-Output "High exit=$invalid; main10 exit=$valid"
if ($invalid -eq 0 -or $valid -ne 0) { throw 'Observed encoder behavior changed' }
