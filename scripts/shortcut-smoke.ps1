# Smoke test for shortcuts pressed while the *page* has focus (P3 task 3.1). Message-only: posts
# to this app's own windows (including the WebView2 child windows), never moves the cursor, never
# uses SendInput, never changes your focus, and parks the window off-screen.
#
#   powershell -ExecutionPolicy Bypass -File scripts\shortcut-smoke.ps1
#
# Only shortcuts without modifiers can be tested this way (F6 here): Ctrl/Alt/Shift are read from
# the real keyboard state, so Ctrl+T and friends need a person. Needs a debug build, network
# access, and no other Inkr running.
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "window-find.ps1")
$OutDir = Join-Path $env:TEMP "inkr-smoke"
New-Item -ItemType Directory -Force $OutDir | Out-Null
Add-Type @"
using System; using System.Collections.Generic; using System.Text; using System.Runtime.InteropServices;
public class K {
  public delegate bool Cb(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x,int y,int w,int hh,uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr h, Cb cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static List<IntPtr> Children(IntPtr root) {
    var all = new List<IntPtr>();
    EnumChildWindows(root, (h, l) => { all.Add(h); return true; }, IntPtr.Zero);
    return all;
  }
  public static string ClassOf(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
}
"@
[K]::SetProcessDPIAware() | Out-Null
$exe = Join-Path $Repo "target\debug\inkr.exe"
$log = Join-Path $OutDir "shortcut.log"
$env:INKR_THEME = "light"
$env:RUST_LOG = "info,inkr=debug,inkr_engine=debug"
# Scripted runs keep their own data (history, session, ...) apart from the user's.
$env:INKR_PROFILE_DIR = Join-Path $env:TEMP "inkr-profile-$PID"
$p = Start-Process $exe -PassThru -RedirectStandardOutput $log
$env:INKR_PROFILE_DIR = $null
Start-Sleep -Seconds 8
$h = Wait-MainWindow $p
[K]::SetWindowPos($h, [IntPtr]::Zero, 5200, 100, 1280, 800, 0x0014) | Out-Null   # off-screen, no activate
[K]::PostMessage($h, 0x6, [IntPtr]1, [IntPtr]::Zero) | Out-Null   # a hidden desktop never activates it
[K]::PostMessage($h, 0x7, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
Start-Sleep -Milliseconds 800

function Pack($x, $y) { return [IntPtr](((($y -band 0xFFFF) -shl 16) -bor ($x -band 0xFFFF))) }
function Title() { $sb = New-Object System.Text.StringBuilder 512; [K]::GetWindowText($h, $sb, 512) | Out-Null; return $sb.ToString() }
function Click($cx, $cy) {
  foreach ($i in 1..2) { [K]::PostMessage($h, 0x200, [IntPtr]0, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 150 }
  [K]::PostMessage($h, 0x201, [IntPtr]1, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 80
  [K]::PostMessage($h, 0x202, [IntPtr]0, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 500
}
function TypeText($text) { foreach ($c in $text.ToCharArray()) { [K]::PostMessage($h, 0x102, [IntPtr][int]$c, [IntPtr]1) | Out-Null; Start-Sleep -Milliseconds 35 } }
function Enter() { [K]::PostMessage($h, 0x100, [IntPtr]0x0D, [IntPtr]0x001C0001) | Out-Null; Start-Sleep -Milliseconds 60; [K]::PostMessage($h, 0x101, [IntPtr]0x0D, [IntPtr]0xC01C0001) | Out-Null }
function WaitTitle($pattern, $seconds) { $end = (Get-Date).AddSeconds($seconds); while ((Get-Date) -lt $end) { if ((Title) -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
function ReadLog() {
  $fs = [System.IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
  try { $text = (New-Object System.IO.StreamReader $fs).ReadToEnd() } finally { $fs.Dispose() }
  return $text -replace ([string][char]27 + "\[[0-9;]*m"), ""
}
function ShortcutCount() { return [regex]::Matches((ReadLog), "page shortcut").Count }
$fail = 0
function Check($label, $ok) { if ($ok) { "  PASS  $label" } else { "  FAIL  $label"; $script:fail++ } }

"--- two tabs, then give the first page keyboard focus"
TypeText "example.com"; Enter
Check "tab 1 loads example.com"     (WaitTitle "Example Domain" 25)
Click 261 26
TypeText "rust-lang.org"; Enter
Check "tab 2 loads rust-lang.org"   (WaitTitle "Rust Programming Language" 25)
Click 124 26   # switching tabs hands keyboard focus to that tab's page
Check "tab 1 is active"             (WaitTitle "Example Domain" 3)
Start-Sleep -Seconds 1

"--- F6 pressed inside the page"
$windows = [K]::Children($h)
"  child windows: " + (($windows | ForEach-Object { [K]::ClassOf($_) } | Group-Object | ForEach-Object { "$($_.Name) x$($_.Count)" }) -join ", ")
$before = ShortcutCount
$sentTo = $null
foreach ($w in $windows) {
  if (-not [K]::IsWindowVisible($w)) { continue }
  [K]::PostMessage($w, 0x100, [IntPtr]0x75, [IntPtr]0x00400001) | Out-Null
  [K]::PostMessage($w, 0x101, [IntPtr]0x75, [IntPtr]0xC0400001) | Out-Null
  Start-Sleep -Milliseconds 900
  if ((ShortcutCount) -gt $before) { $sentTo = [K]::ClassOf($w); break }
}
Check "the engine caught the key and forwarded it ($sentTo)" ($null -ne $sentTo)
Check "it was recognised as the address-bar shortcut" ((ReadLog) -match "page shortcut[^\r\n]*FocusOmnibox")
Start-Sleep -Seconds 1
TypeText "iana.org"; Enter
Check "the app focused the address bar: typing and Enter navigated tab 1" (WaitTitle "Internet Assigned Numbers Authority" 25)
$logText = ReadLog
Check "no panic or error in the log" (-not ($logText -match "panicked|ERROR inkr"))

[K]::PostMessage($h, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
$p.WaitForExit(15000) | Out-Null
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
"--- $fail failure(s); log in $log"
exit $fail
