param(
    [string]$TargetDirectory = 'D:\octavius-tauri-target',
    [string]$GStreamerRoot = 'C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64'
)

$ErrorActionPreference = 'Stop'
$deps = Join-Path $TargetDirectory 'debug\deps'
$output = Join-Path ([System.IO.Path]::GetTempPath()) ('octavius-audit-' + [guid]::NewGuid().ToString())
New-Item -ItemType Directory -Path $output | Out-Null
$oldPath = $env:PATH
try {
    $env:PATH = (Join-Path $GStreamerRoot 'bin') + ';' + $oldPath
    foreach ($name in @('audio-split', 'waveform')) {
        $source = Join-Path $PSScriptRoot ("verify-native-{0}.rs" -f $name)
        $executable = Join-Path $output ("verify-{0}.exe" -f $name)
        $arguments = @('--edition=2021', '-C', 'debuginfo=0', '-L', "dependency=$deps",
            '-L', ('native=' + (Join-Path $GStreamerRoot 'lib')),
            '--extern', ('ner_audio=' + (Join-Path $deps 'libner_audio-9b9c65880422171c.rlib')))
        if ($name -eq 'audio-split') {
            $arguments += @('--extern', ('ner_protocol=' + (Join-Path $deps 'libner_protocol-734d7bea687f4c24.rlib')),
                '--extern', ('serde_json=' + (Join-Path $deps 'libserde_json-ef830afa933dc0ba.rlib')))
        }
        & rustc @arguments $source '-o' $executable
        if ($LASTEXITCODE -ne 0) { throw "Compilation failed for $name" }
        & $executable (Join-Path $output ("fixtures-{0}" -f $name))
        if ($LASTEXITCODE -ne 0) { throw "Evidence harness failed for $name" }
    }
} finally {
    $env:PATH = $oldPath
    Write-Output "Evidence output retained at $output"
}
