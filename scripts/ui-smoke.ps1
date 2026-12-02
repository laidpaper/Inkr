# UI smoke test for the title-bar controls. Message-only: it talks ONLY to this app's own window
# via PostMessage/SendMessage, so it never moves your cursor, never uses SendInput/mouse_event,
# never changes focus, and parks the window off-screen. Safe to run while you use the computer.
#
#   powershell -ExecutionPolicy Bypass -File scripts\ui-smoke.ps1 [-Theme light|dark]
#
# Needs a debug build (`cargo build`) and no other Inkr running. The circle positions
# ($W-66 / $W-44 / $W-22 at y=22) mirror crates/ui/src/window_controls.rs; update them if that
# layout changes. Captures go to %TEMP%\inkr-smoke.
#
# What it cannot prove (needs a real mouse): dragging the window, Windows 11 snap layouts, the
# cursor shape at the edges, behavior at other display scales.
param([string]$Theme = "light")
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "window-find.ps1")
$OutDir = Join-Path $env:TEMP "inkr-smoke"
New-Item -ItemType Directory -Force $OutDir | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public class N {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Rr,B; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int X,Y; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref P p);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x,int y,int w,int hh,uint f);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int c);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
}
"@
[N]::SetProcessDPIAware() | Out-Null
$env:INKR_THEME = $Theme
$exe = Join-Path $Repo "target\debug\inkr.exe"
# Scripted runs keep their own data (history, session, ...) apart from the user's.
$env:INKR_PROFILE_DIR = Join-Path $env:TEMP "inkr-profile-$PID"
$p = Start-Process $exe -PassThru -RedirectStandardOutput (Join-Path $OutDir "run.log")
$env:INKR_PROFILE_DIR = $null
Start-Sleep -Seconds 8
$h = Wait-MainWindow $p
# Park the window off-screen without activating it (SWP_NOZORDER | SWP_NOACTIVATE).
[N]::SetWindowPos($h, [IntPtr]::Zero, 5200, 100, 1280, 800, 0x0014) | Out-Null
Start-Sleep -Milliseconds 800

function Pack($x, $y) { return [IntPtr](((($y -band 0xFFFF) -shl 16) -bor ($x -band 0xFFFF))) }
function ScreenXY($cx, $cy) { $pt = New-Object N+P; $pt.X = $cx; $pt.Y = $cy; [N]::ClientToScreen($h, [ref]$pt) | Out-Null; return $pt }
# GPUI refreshes hover/hit state once per frame, so post a few mouse moves before asking.
function Settle($cx, $cy) { foreach ($i in 1..3) { [N]::PostMessage($h, 0x200, [IntPtr]0, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 300 } }
function HitCode($cx, $cy) { Settle $cx $cy; $s = ScreenXY $cx $cy; return [int]([N]::SendMessage($h, 0x84, [IntPtr]::Zero, (Pack $s.X $s.Y)).ToInt64()) }
# What Windows itself sends for a click on a non-client area: WM_NCLBUTTONDOWN then WM_NCLBUTTONUP,
# wParam = hit-test code, lParam = screen coordinates.
function NcClick($cx, $cy) {
  $code = HitCode $cx $cy
  $s = ScreenXY $cx $cy
  [N]::PostMessage($h, 0xA1, [IntPtr]$code, (Pack $s.X $s.Y)) | Out-Null; Start-Sleep -Milliseconds 120
  [N]::PostMessage($h, 0xA2, [IntPtr]$code, (Pack $s.X $s.Y)) | Out-Null; Start-Sleep -Milliseconds 1200
  return $code
}
function Capture() {
  $r = New-Object N+R; [N]::GetWindowRect($h, [ref]$r) | Out-Null
  $bmp = New-Object System.Drawing.Bitmap ($r.Rr-$r.L), ($r.B-$r.T)
  $g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc(); [N]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose()
  return $bmp
}
function Pixel($cx, $cy) { $bmp = Capture; $c = $bmp.GetPixel(8 + $cx, $cy); $bmp.Dispose(); return ("#{0:X2}{1:X2}{2:X2}" -f $c.R, $c.G, $c.B) }
function Save($name) { $bmp = Capture; $bmp.Save((Join-Path $OutDir ("smoke_" + $Theme + "_" + $name + ".png"))); $bmp.Dispose() }

$c = New-Object N+R; [N]::GetClientRect($h, [ref]$c) | Out-Null; $W = $c.Rr
"client $W x $($c.B); cursor and focus untouched; window parked at 5200,100"
$minX = $W - 66; $maxX = $W - 44; $closeX = $W - 22; $y = 22
$names = @{1="HTCLIENT";2="HTCAPTION";8="HTMINBUTTON";9="HTMAXBUTTON";20="HTCLOSE";12="HTTOP"}
function Name($c) { if ($names.ContainsKey($c)) { return $names[$c] } else { return "code $c" } }
$fail = 0
function Check($label, $ok) { if ($ok) { "  PASS  $label" } else { "  FAIL  $label"; $script:fail++ } }

"--- hit-test codes"
Check "minimize circle -> HTMINBUTTON"  ((HitCode $minX $y) -eq 8)
Check "maximize circle -> HTMAXBUTTON"  ((HitCode $maxX $y) -eq 9)
Check "close circle    -> HTCLOSE"      ((HitCode $closeX $y) -eq 20)
Check "empty strip     -> HTCAPTION"    ((HitCode 700 26) -eq 2)
Check "tab 1           -> HTCLIENT"     ((HitCode 120 26) -eq 1)
Check "top resize band -> HTTOP"        ((HitCode 700 1) -eq 12)

"--- circle colors (PrintWindow pixel at the circle centers)"
# Make sure the window counts as inactive (Windows may have given it the foreground when the
# user was idle): grey circles.
[N]::PostMessage($h, 0x6, [IntPtr]0, [IntPtr]::Zero) | Out-Null   # WM_ACTIVATE / WA_INACTIVE
Start-Sleep -Milliseconds 900
Settle 700 26
$grey = Pixel $maxX $y
Check "inactive window: circles are grey ($grey)" ($grey -eq (Pixel $closeX $y))
Settle $maxX $y
$hover = Pixel $maxX $y
Check "hovering a circle shows its (darker) color ($hover)" ($hover -ne $grey)
Settle 700 26
[N]::PostMessage($h, 0x6, [IntPtr]1, [IntPtr]::Zero) | Out-Null   # WM_ACTIVATE / WA_ACTIVE
Start-Sleep -Milliseconds 900
$active = Pixel $maxX $y
Check "active window: circles are colored ($active)" ($active -ne $grey)
Save "active"

"--- non-client clicks, as Windows sends them"
$null = NcClick $maxX $y
Check "Maximize circle  -> window maximized" ([N]::IsZoomed($h))
$c2 = New-Object N+R; [N]::GetClientRect($h, [ref]$c2) | Out-Null
$null = NcClick ($c2.Rr - 44) $y
Check "Maximize again   -> window restored" (-not [N]::IsZoomed($h))
$null = NcClick $minX $y
Check "Minimize circle  -> window minimized" ([N]::IsIconic($h))
[N]::ShowWindow($h, 9) | Out-Null; Start-Sleep -Milliseconds 800
$s = ScreenXY 700 26
[N]::PostMessage($h, 0xA3, [IntPtr]2, (Pack $s.X $s.Y)) | Out-Null   # WM_NCLBUTTONDBLCLK on HTCAPTION
Start-Sleep -Milliseconds 1500
Check "double-click empty strip -> window maximized" ([N]::IsZoomed($h))
[N]::ShowWindow($h, 9) | Out-Null; Start-Sleep -Milliseconds 800
$c3 = New-Object N+R; [N]::GetClientRect($h, [ref]$c3) | Out-Null
$null = NcClick ($c3.Rr - 22) $y
$alive = Get-Process -Id $p.Id -ErrorAction SilentlyContinue
Check "Close circle     -> process exited" (-not $alive)
if ($alive) { Stop-Process -Id $p.Id -Force }

"--- $fail failure(s); captures in $OutDir"
exit $fail
