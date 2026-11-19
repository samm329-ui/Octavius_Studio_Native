Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class SwMC {
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f,uint dx,uint dy,uint d,IntPtr e);
  public static void Click(int x,int y){ SetCursorPos(x,y); mouse_event(0x0002,0,0,0,IntPtr.Zero); mouse_event(0x0004,0,0,0,IntPtr.Zero); }
}
'@

$log = 'D:\Octavius_Studio_Native\verify\gui-ab\switch-script.log'
function Say($m) { Add-Content -Path $log -Value ("{0} {1}" -f (Get-Date -Format 'HH:mm:ss.fff'), $m) }
Set-Content $log -Value 'switch start'

$p = Get-Process -Id 25172 -ErrorAction Stop
$root = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
function Find-ByName($name) {
  $r = [System.Windows.Automation.AutomationElement]::FromHandle($p.MainWindowHandle)
  $all = $r.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  foreach ($e in $all) { if ($e.Current.Name -eq $name) { return $e } }
  return $null
}

# Ensure menu closed, then open File.
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Start-Sleep -Milliseconds 300
$file = Find-ByName 'File'
if (-not $file) { Say 'File button missing'; exit 1 }
$file.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
Start-Sleep -Milliseconds 900
$op = Find-ByName 'Open Project.'
Say ("OpenProject found={0}" -f ($null -ne $op))
if (-not $op) { Say 'menu item missing'; exit 2 }
$r = $op.Current.BoundingRectangle
Say ("OpenProject rect={0},{1} {2}x{3}" -f [int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height)
[SwMC]::Click([int]($r.X + $r.Width/2), [int]($r.Y + $r.Height/2))
Start-Sleep -Seconds 4

# The native picker is a separate top-level window. Type the path via SendKeys.
$path = 'C:\Users\jishu\AppData\Roaming\studio.octavius.editor\projects\project-d90e4ec2b408425281075\project-d90e4ec2b408425281075.octavius'
[System.Windows.Forms.SendKeys]::SendWait('^a')
[System.Windows.Forms.SendKeys]::SendWait($path)
Start-Sleep -Milliseconds 500
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep -Seconds 8
Say 'path typed + enter'
Add-Content -Path $log -Value ('windows: ' + ((Get-Process | Where-Object { $_.MainWindowTitle -ne '' } | ForEach-Object { $_.ProcessName + '=' + $_.MainWindowTitle }) -join ' | '))
