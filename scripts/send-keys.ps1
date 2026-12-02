# Send keystrokes to the StudySpace window (dev tooling for screenshot automation on Windows).
# Usage: powershell -ExecutionPolicy Bypass -File scripts/send-keys.ps1 -Keys "^r" [-Title StudySpace]
# Keys use System.Windows.Forms.SendKeys syntax: ^ = Ctrl, + = Shift, % = Alt, {TAB}, {ENTER}.
param(
  [Parameter(Mandatory = $true)][string]$Keys,
  [string]$Title = "StudySpace",
  [int]$WaitMs = 600
)
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class W2 {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
}
"@
$p = Get-Process | Where-Object { $_.MainWindowTitle -eq $Title } | Select-Object -First 1
if (-not $p) { Write-Error "Window '$Title' not found"; exit 1 }
[W2]::ShowWindow($p.MainWindowHandle, 9) | Out-Null
[W2]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
Start-Sleep -Milliseconds 300
[System.Windows.Forms.SendKeys]::SendWait($Keys)
Start-Sleep -Milliseconds $WaitMs
Write-Output "sent"
