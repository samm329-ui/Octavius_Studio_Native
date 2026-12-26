param([Parameter(Mandatory = $true)][string]$OutputPath)
$ErrorActionPreference = 'Stop'
$stream = [System.IO.File]::Open($OutputPath, [System.IO.FileMode]::CreateNew, [System.IO.FileAccess]::Write, [System.IO.FileShare]::ReadWrite)
$writer = [System.IO.StreamWriter]::new($stream)
try {
    Get-Counter -Counter '\GPU Process Memory(*)\Dedicated Usage' -SampleInterval 1 -MaxSamples 12 | ForEach-Object {
        $samples = @($_.CounterSamples | ForEach-Object {
            @{ instance = $_.InstanceName; bytes = $_.CookedValue }
        })
        $row = @{ time = $_.Timestamp.ToUniversalTime().ToString('o'); samples = $samples }
        $writer.WriteLine(($row | ConvertTo-Json -Depth 5 -Compress))
        $writer.Flush()
    }
} finally {
    $writer.Dispose()
    $stream.Dispose()
}
