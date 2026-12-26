# Octavius Studio launcher - GStreamer preview, static frontend.
# Port-independent: serves the built frontend on the first free port at or
# above 3001 and points the shell's main webview at it (OCTAVIUS_DEV_URL).
# Cargo output is merged by cmd before PowerShell sees it, so warnings are
# logged as warnings instead of red NativeCommandError records.

$ErrorActionPreference = 'Stop'
$root = 'D:\Octavius_Studio_Native'
$logDir = Join-Path $PSScriptRoot 'logs'
New-Item -ItemType Directory -Force -Path $logDir | Out-Null
$logFile = Join-Path $logDir 'tauri-dev.log'

$gst = 'C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64'
$env:PATH = "$gst\bin;$env:USERPROFILE\.cargo\bin;$env:PATH"
$env:LIBCLANG_PATH = "$env:USERPROFILE\AppData\Roaming\Python\Python312\site-packages\clang\native"
$env:CARGO_TARGET_DIR = 'D:\octavius-tauri-target'
$env:GST_PLUGIN_PATH = "$gst\lib\gstreamer-1.0"
$env:GST_PLUGIN_SCANNER_1_0 = "$gst\libexec\gstreamer-1.0\gst-plugin-scanner.exe"
$env:OCTAVIUS_VIDEO_DECODER = 'gstreamer'
$env:RUST_LOG = 'ner_decoder=info'

function Test-FrontendPortFree([int]$candidate) {
    $listener = $null
    try {
        $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::IPv6Loopback, $candidate)
        $listener.Start()
        return $true
    } catch {
        return $false
    } finally {
        if ($listener) { $listener.Stop() }
    }
}

$port = $null
foreach ($candidate in 3001..3099) {
    if (Test-FrontendPortFree $candidate) { $port = $candidate; break }
}
if (-not $port) { throw 'No free frontend port in 3001-3099' }

$frontend = Join-Path $root 'apps\editor-ui'
if (-not (Test-Path (Join-Path $frontend 'out\index.html'))) {
    Write-Warning "Built frontend not found at $frontend\out - run the frontend build first."
}

Write-Host "Starting static frontend on http://[::1]:$port ..."
$env:PORT = "$port"
$server = Start-Process -FilePath 'node' -ArgumentList 'scripts\static-serve.mjs' `
    -WorkingDirectory $frontend -WindowStyle Minimized -PassThru

$ready = $false
for ($i = 0; $i -lt 50; $i++) {
    try {
        $client = [System.Net.Sockets.TcpClient]::new([System.Net.IPAddress]::IPv6Loopback, $port)
        $client.Close()
        $ready = $true
        break
    } catch {
        Start-Sleep -Milliseconds 200
    }
}
if (-not $ready) { Write-Warning "Static frontend did not become ready on port $port" }

# Tauri embeds devUrl at compile time; the shell honours this debug-only override.
if ($port -ne 3001) { $env:OCTAVIUS_DEV_URL = "http://localhost:$port" }

"===== run $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss') port=$port =====" |
    Tee-Object -FilePath $logFile -Append | Out-Null
Write-Host "Starting Octavius Studio (GStreamer preview decoder)..."
Write-Host "Logging console output to $logFile"

Push-Location (Join-Path $root 'apps\desktop\src-tauri')
try {
    cmd /c 'cargo run 2>&1' | Tee-Object -FilePath $logFile -Append
} finally {
    Pop-Location
    if ($server -and -not $server.HasExited) {
        Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue
    }
}