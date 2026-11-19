param(
  [Parameter(Mandatory=$true)][string[]]$Tags
)

$root = Split-Path -Parent $MyInvocation.MyCommand.Path

function Get-Pct([double[]]$Values, [double]$P) {
  if ($Values.Count -eq 0) { return 0 }
  $s = @($Values | Sort-Object)
  $idx = [int][Math]::Round(($s.Count - 1) * $P)
  return $s[[Math]::Min($idx, $s.Count - 1)]
}
function Show([string]$Name, [double[]]$Values, [string]$Unit) {
  if ($Values.Count -eq 0) { Write-Output ("  {0,-34} n=0" -f $Name); return }
  $p50 = Get-Pct $Values 0.50
  $p95 = Get-Pct $Values 0.95
  Write-Output ("  {0,-34} n={1} p50={2:N0}{3} p95={4:N0}{5}" -f $Name, $Values.Count, $p50, $Unit, $p95, $Unit)
}

foreach ($tag in $Tags) {
  $dir = Join-Path $root 'runs' $tag
  Write-Output "=== $tag ==="
  $ready = @(); $present = @(); $attach = @(); $raster = @(); $media = @(); $composite = @(); $deliverFps = @(); $results = @()
  Get-ChildItem $dir -Directory | ForEach-Object {
    $run = $_.FullName
    $vlog = Join-Path $run 'verify.log'
    $out = Join-Path $run 'app.out.log'
    if (Test-Path $vlog) {
      $vt = Get-Content $vlog -Raw
      if ($vt -match 'ready t\+([\d.]+)s') { $ready += [double]$Matches[1] }
      if ($vt -match 'RESULT=(PASS|FAIL)') { $results += $Matches[1] }
      # Delivery rate from the 10-second P1 play window.
      $p1 = @(Get-Content $vlog | Where-Object { $_ -match '^P1 ' })
      if ($p1.Count -ge 2) {
        $first = $p1[0]; $last = $p1[-1]
        if ($first -match 'delivery=(\d+)' -and $last -match 'delivery=(\d+)') {
          $d0 = [double]$Matches[1]
          $d1 = [double]($last -replace '.*delivery=(\d+).*','$1')
          $deliverFps += (($d1 - $d0) / ($p1.Count - 1))
        }
      }
    }
    if (Test-Path $out) {
      $lines = Get-Content $out
      $build = $lines | Where-Object { $_ -match '\[NATIVE-PREVIEW\]\[BUILD\]' } | Select-Object -First 1
      $att = $lines | Where-Object { $_ -match '\[FRAME-STREAM\] stream attached' } | Select-Object -First 1
      $pres = $lines | Where-Object { $_ -match '\[NATIVE-PREVIEW\]\[PRESENT\] frame delivered' } | Select-Object -First 1
      function Ms([string]$line) {
        if ($line -match 'T(\d\d):(\d\d):(\d\d)\.(\d+)Z') {
          return ([int]$Matches[1]*3600 + [int]$Matches[2]*60 + [int]$Matches[3])*1000 + [double]('0.'+$Matches[4])*1000
        }
        return 0
      }
      if ($build -and $att) { $attach += ((Ms $att) - (Ms $build)) }
      if ($build -and $pres) { $present += ((Ms $pres) - (Ms $build)) }
      foreach ($l in $lines | Where-Object { $_ -match 'render\.scene\.stages' }) {
        if ($l -match 'raster_us=(\d+)') { $raster += [double]$Matches[1] }
        if ($l -match 'raster_media_us=(\d+)') { $media += [double]$Matches[1] }
        if ($l -match 'raster_composite_us=(\d+)') { $composite += [double]$Matches[1] }
      }
    }
  }
  Show 'ready (verify, s)' $ready 's'
  Show 'stream attach after BUILD (ms)' $attach 'ms'
  Show 'first PRESENT after BUILD (ms)' $present 'ms'
  Show 'raster_us (all live/parked frames)' $raster 'us'
  Show '  raster_media_us' $media 'us'
  Show '  raster_composite_us' $composite 'us'
  Show 'delivery takes / s (P1 window)' $deliverFps '/s'
  $pass = @($results | Where-Object { $_ -eq 'PASS' }).Count
  Write-Output ("  verify RESULT: PASS={0}/{1}" -f $pass, $results.Count)
  Write-Output ''
}
Write-Output 'UNMEASURED by this capture: WebView2 paint, frontend GPU upload,'
Write-Output '  frontend frame latency, CPU/GPU utilisation, allocation/copy counts,'
Write-Output '  visual parity of effects/masks/transitions.'
