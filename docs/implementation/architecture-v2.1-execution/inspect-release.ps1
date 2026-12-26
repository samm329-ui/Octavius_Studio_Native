param(
  [Parameter(Mandatory=$true)][string]$Executable,
  [Parameter(Mandatory=$true)][string]$Msi
)
$ErrorActionPreference = 'Stop'
$exeItem = Get-Item -LiteralPath $Executable
$msiItem = Get-Item -LiteralPath $Msi
$installer = New-Object -ComObject WindowsInstaller.Installer
$database = $installer.OpenDatabase($msiItem.FullName, 0)
$view = $database.OpenView('SELECT `Property`, `Value` FROM `Property`')
$view.Execute()
$properties = @{}
while ($record = $view.Fetch()) {
  $properties[$record.StringData(1)] = $record.StringData(2)
}
$view.Close()
$fileView = $database.OpenView('SELECT `FileName` FROM `File`')
$fileView.Execute()
$names = @()
while ($record = $fileView.Fetch()) { $names += $record.StringData(1) }
$fileView.Close()
$result = [ordered]@{
  executable = $exeItem.FullName
  executable_bytes = $exeItem.Length
  executable_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $Executable).Hash
  product_version = $exeItem.VersionInfo.ProductVersion
  msi = $msiItem.FullName
  msi_bytes = $msiItem.Length
  msi_sha256 = (Get-FileHash -Algorithm SHA256 -LiteralPath $Msi).Hash
  msi_properties = $properties
  msi_file_count = $names.Count
  diagnostic_probe_entries = @($names | Where-Object { $_ -match 'chrome_launch_probe' })
  executable_signature = (Get-AuthenticodeSignature -LiteralPath $Executable).Status.ToString()
  msi_signature = (Get-AuthenticodeSignature -LiteralPath $Msi).Status.ToString()
}
$result | ConvertTo-Json -Depth 5
