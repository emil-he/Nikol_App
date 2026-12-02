# Click at a point relative to the StudySpace window's top-left (dev tooling for screenshot automation).
# Usage: powershell -ExecutionPolicy Bypass -File scripts/click.ps1 -X 400 -Y 220
param([Parameter(Mandatory = $true)][int]$X, [Parameter(Mandatory = $true)][int]$Y, [string]$Title = "StudySpace", [int]$WaitMs = 800)
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class W3 {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(int f, int dx, int dy, int d, int e);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[W3]::SetProcessDPIAware() | Out-Null
$p = Get-Process | Where-Object { $_.MainWindowTitle -eq $Title } | Select-Object -First 1
if (-not $p) { Write-Error "Window '$Title' not found"; exit 1 }
[W3]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
$r = New-Object W3+RECT
[W3]::GetWindowRect($p.MainWindowHandle, [ref]$r) | Out-Null
[W3]::SetCursorPos($r.Left + $X, $r.Top + $Y) | Out-Null
Start-Sleep -Milliseconds 120
[W3]::mouse_event(0x0002, 0, 0, 0, 0); [W3]::mouse_event(0x0004, 0, 0, 0, 0)
Start-Sleep -Milliseconds $WaitMs
Write-Output "clicked"
