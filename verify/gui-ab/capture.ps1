param(
  [Parameter(Mandatory=$true)][string]$Binary,
  [Parameter(Mandatory=$true)][string]$Tag,
  [int]$Runs = 5,
  [int]$TimeoutSeconds = 130
)

# Captures one build under the built-in deterministic playback driver.
# REQUIRES the active project to already be the 4K project (set by the user).
# Do NOT change the active project from this script.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$outRoot = Join-Path $root 'runs' $Tag
New-Item -ItemType Directory -Force -Path $outRoot | Out-Null
$verifyLog = Join-Path $env:TEMP 'octavius_preview_verify.txt'

Write-Output "CAPTURE tag=$Tag binary=$Binary runs=$Runs"
for ($run = 1; $run -le $Runs; $run++) {
  $dir = Join-Path $outRoot ("run{0:D2}" -f $run)
  New-Item -ItemType Directory -Force -Path $dir | Out-Null
  $stdout = Join-Path $dir 'app.out.log'
  $stderr = Join-Path $dir 'app.err.log'
  if (Test-Path $verifyLog) { Remove-Item $verifyLog -Force }
  $env:RUST_LOG = 'native_preview=debug'
  $env:OCTAVIUS_PREVIEW_VERIFY = '1'
  $p = Start-Process -FilePath $Binary -RedirectStandardOutput $stdout -RedirectStandardError $stderr -PassThru
  # The verify worker writes RESULT=... after play + seek + resume (~21 s after ready).
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  $done = $false
  while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 500
    if (Test-Path $verifyLog) {
      $text = Get-Content $verifyLog -Raw -ErrorAction SilentlyContinue
      if ($text -match 'RESULT=(PASS|FAIL)') { $done = $true; break }
    }
    if ($p.HasExited) { break }
  }
  if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
  if (Test-Path $verifyLog) { Copy-Item $verifyLog (Join-Path $dir 'verify.log') -Force }
  $result = if ($done) { 'completed' } else { 'timeout/killed' }
  Write-Output ("  run {0}: {1} (verify={2})" -f $run, $result, $(if (Test-Path (Join-Path $dir 'verify.log')) { 'saved' } else { 'missing' }))
  Start-Sleep -Seconds 2
}
Write-Output "CAPTURE DONE: $outRoot"
