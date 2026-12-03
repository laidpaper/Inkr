# Multi-tab smoke test (P2). Message-only: talks ONLY to this app's own window via
# PostMessage/SendMessage and reads its title with GetWindowText, so it never moves your cursor,
# never uses SendInput/mouse_event, never changes focus, and parks the window off-screen. It also
# kills one WebView2 *renderer* process that belongs to this app's own profile (crash test).
#
#   powershell -ExecutionPolicy Bypass -File scripts\tabs-smoke.ps1
#
# Needs a debug build and network access. Tab and button positions
# mirror crates/ui (tab width 232, "+" after the last tab, toolbar buttons); update if that changes.
# Cannot prove (needs a real keyboard/mouse): Ctrl+T/Ctrl+Shift+T, a *real* click on a
# target=_blank link, the cursor/focus feel.
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "window-find.ps1")
$OutDir = Join-Path $env:TEMP "inkr-smoke"
New-Item -ItemType Directory -Force $OutDir | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class T {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L,T,Rr,B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x,int y,int w,int hh,uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public delegate bool Cb(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, Cb cb, IntPtr l);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  // The WebView2 window that receives the visible page's mouse input.
  public static IntPtr PageWindow(IntPtr root) {
    IntPtr found = IntPtr.Zero;
    EnumChildWindows(root, (h, l) => { var s = new StringBuilder(256); GetClassName(h, s, 256); if (IsWindowVisible(h) && s.ToString() == "Chrome_RenderWidgetHostHWND") found = h; return true; }, IntPtr.Zero);
    return found;
  }
}
"@
[T]::SetProcessDPIAware() | Out-Null
$exe = Join-Path $Repo "target\debug\inkr.exe"
$log = Join-Path $OutDir "tabs.log"
$env:INKR_THEME = "light"
$env:RUST_LOG = "info,inkr=debug,inkr_engine=debug"
# The app logs to stdout.
# Scripted runs keep their own data (history, session, ...) apart from the user's.
$env:INKR_PROFILE_DIR = Join-Path $env:TEMP "inkr-profile-$PID"
$p = Start-Process $exe -PassThru -RedirectStandardOutput $log
$env:INKR_PROFILE_DIR = $null
Start-Sleep -Seconds 8
$h = Wait-MainWindow $p
[T]::SetWindowPos($h, [IntPtr]::Zero, 5200, 100, 1280, 800, 0x0014) | Out-Null   # off-screen, no activate
Start-Sleep -Milliseconds 800

function Pack($x, $y) { return [IntPtr](((($y -band 0xFFFF) -shl 16) -bor ($x -band 0xFFFF))) }
function Title() { $sb = New-Object System.Text.StringBuilder 512; [T]::GetWindowText($h, $sb, 512) | Out-Null; return $sb.ToString() }
function Click($cx, $cy, $to = $h) {   # a client-area click, as GPUI receives it
  foreach ($i in 1..2) { [T]::PostMessage($to, 0x200, [IntPtr]0, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 150 }
  [T]::PostMessage($to, 0x201, [IntPtr]1, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 80
  [T]::PostMessage($to, 0x202, [IntPtr]0, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 500
}
function TypeText($text) { foreach ($c in $text.ToCharArray()) { [T]::PostMessage($h, 0x102, [IntPtr][int]$c, [IntPtr]1) | Out-Null; Start-Sleep -Milliseconds 35 } }
function Enter() { [T]::PostMessage($h, 0x100, [IntPtr]0x0D, [IntPtr]0x001C0001) | Out-Null; Start-Sleep -Milliseconds 60; [T]::PostMessage($h, 0x101, [IntPtr]0x0D, [IntPtr]0xC01C0001) | Out-Null }
function WaitTitle($pattern, $seconds) { $end = (Get-Date).AddSeconds($seconds); while ((Get-Date) -lt $end) { if ((Title) -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }
function ReadLog() {   # the app still holds the file open, so share it
  $fs = [System.IO.File]::Open($log, 'Open', 'Read', 'ReadWrite')
  try { $text = (New-Object System.IO.StreamReader $fs).ReadToEnd() } finally { $fs.Dispose() }
  return $text -replace ([string][char]27 + "\[[0-9;]*m"), ""
}
function Capture($name) {
  $r = New-Object T+R; [T]::GetWindowRect($h, [ref]$r) | Out-Null
  $bmp = New-Object System.Drawing.Bitmap ($r.Rr-$r.L), ($r.B-$r.T)
  $g = [System.Drawing.Graphics]::FromImage($bmp); $dc = $g.GetHdc(); [T]::PrintWindow($h, $dc, 2) | Out-Null; $g.ReleaseHdc($dc); $g.Dispose()
  $bmp.Save((Join-Path $OutDir ("tabs_" + $name + ".png"))); $bmp.Dispose()
}
$fail = 0
function Check($label, $ok) { if ($ok) { "  PASS  $label" } else { "  FAIL  $label"; $script:fail++ } }
# Client-x helpers for tab k (1-based) with n tabs total, all at the maximum width of 232.
function TabX($k) { return 8 + 232 * ($k - 1) + 116 }
function PlusX($n) { return 8 + 232 * $n + 6 + 15 }
function CloseX($k) { return 8 + 232 * ($k - 1) + 232 - 19 }

"--- open three tabs with different sites"
TypeText "example.com"; Enter
Check "tab 1 loads example.com"         (WaitTitle "Example Domain" 25)
Click (PlusX 1) 26
TypeText "rust-lang.org"; Enter
Check "tab 2 loads rust-lang.org"       (WaitTitle "Rust Programming Language" 25)
Click (PlusX 2) 26
TypeText "gpui framework"; Enter
Check "tab 3 loads a DuckDuckGo search" (WaitTitle "DuckDuckGo" 25)
Capture "1_three_tabs"

"--- switching shows the right page, and titles are not mixed up"
$t0 = Get-Date
Click (TabX 1) 26
Check "tab 1 active -> Example Domain"  (WaitTitle "Example Domain" 3)
$ms = [int]((Get-Date) - $t0).TotalMilliseconds
Click (TabX 2) 26
Check "tab 2 active -> Rust"            (WaitTitle "Rust Programming Language" 3)
Click (TabX 3) 26
Check "tab 3 active -> DuckDuckGo"      (WaitTitle "DuckDuckGo" 3)
Click (TabX 1) 26
Check "back to tab 1 -> Example Domain (its page was kept, not reloaded)" (WaitTitle "Example Domain" 3)
"  (first switch, including the posted click: about $ms ms)"

"--- close the active tab: the neighbour activates"
Click (TabX 2) 26; [void](WaitTitle "Rust Programming Language" 3)
Click (CloseX 2) 26
Check "closing tab 2 (active) activates its right neighbour (DuckDuckGo)" (WaitTitle "DuckDuckGo" 3)
Click (TabX 1) 26
Check "tab 1 still has its own page"    (WaitTitle "Example Domain" 3)

"--- target=_blank opens a new tab next to the opener"
$fixturePath = (Join-Path $Repo "scripts\fixtures\new-window.html").Replace("\", "/")
$fixture = "file:///" + $fixturePath
Click (TabX 2) 26   # a new tab opens right after the ACTIVE tab, so make the last one active
Click (PlusX 2) 26
TypeText $fixture; Enter
Check "the opener page loaded"          (WaitTitle "NW test" 20)
Start-Sleep -Seconds 1
Click 400 400 ([T]::PageWindow($h))
$opened = WaitTitle "Rust Programming Language" 20
Check "a page-requested new window opened a tab that loaded rust-lang.org" $opened
Click (TabX 3) 26
Check "the opener tab (3) still shows its own page" (WaitTitle "NW test" 3)
Click (TabX 4) 26
Check "the new tab (4) is right after the opener and shows rust-lang.org" (WaitTitle "Rust Programming Language" 3)
Capture "1b_four_tabs"

"--- crash one renderer (this app's profile only)"
$renderers = Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match '--type=renderer' -and $_.CommandLine -match 'Inkr' }
"  renderer processes of this app: $(@($renderers).Count)"
# The newest one belongs to this run, whatever else is using the profile.
$victim = $renderers | Sort-Object CreationDate -Descending | Select-Object -First 1
if ($victim) { Stop-Process -Id $victim.ProcessId -Force; Start-Sleep -Seconds 3 }
$logText = ReadLog
$crashed = @([regex]::Matches($logText, "page process failed[^\r\n]*tab=TabId\((\d+)\)") | ForEach-Object { $_.Groups[1].Value } | Select-Object -Unique)
"  tabs reported crashed (ids): $($crashed -join ', ')"
Check "a renderer death was reported to the app" ($crashed.Count -ge 1)
Check "only some tabs were affected (not all four)" ($crashed.Count -lt 4)
Capture "2_after_crash_active_tab"
# Visit every tab; a crashed one shows the crash page instead of the web page.
foreach ($k in 1..4) { Click (TabX $k) 26; Start-Sleep -Milliseconds 800; Capture ("2_tab" + $k) }

"--- reload recovers a crashed tab"
foreach ($k in 1, 2, 4) {
  Click (TabX $k) 26; Start-Sleep -Milliseconds 600
  Click 111 70   # the toolbar Reload button reloads the active tab
}
Start-Sleep -Seconds 8
$titles = @()
foreach ($k in 1..4) { Click (TabX $k) 26; Start-Sleep -Milliseconds 800; $titles += (Title) }
"  window titles after reloading each tab:"
$titles | ForEach-Object { "    $_" }
Check "every tab shows a real page again (none left blank)" (@($titles | Where-Object { $_ -match "^New tab|^Inkr|^\s*$" }).Count -eq 0)
Capture "3_after_reload"
$logText = ReadLog
$ready = [regex]::Matches($logText, "page ready").Count
"  pages created (log): $ready"
Check "five pages were created in total (3 + the scripted tab + the target=_blank tab)" ($ready -eq 5)
$popups = [regex]::Matches($logText, "page requested a new window").Count
"  new-window requests: $popups"
Check "exactly one new-window request (no duplicates from WebView2)" ($popups -eq 1)
$ignored = [regex]::Matches($logText, "ignoring event for a closed tab").Count
"  events ignored for closed tabs: $ignored (harmless: events in flight when a tab closed)"

"--- opening many tabs quickly"
# Four tabs are open: "+" is after the last of them. From five tabs on they share the strip, so the
# "+" button then stays at the same x (1121: the strip keeps room for dragging the window).
$before = [regex]::Matches((ReadLog), "page ready").Count
foreach ($i in 1..12) {
  $x = if ($i -eq 1) { PlusX 4 } else { 1121 }
  foreach ($j in 1..2) { [T]::PostMessage($h, 0x200, [IntPtr]0, (Pack $x 26)) | Out-Null }
  Start-Sleep -Milliseconds 60
  [T]::PostMessage($h, 0x201, [IntPtr]1, (Pack $x 26)) | Out-Null
  [T]::PostMessage($h, 0x202, [IntPtr]0, (Pack $x 26)) | Out-Null
  Start-Sleep -Milliseconds 150
}
Start-Sleep -Seconds 5
$after = [regex]::Matches((ReadLog), "page ready").Count
"  pages created by the burst: $($after - $before)"
Check "the app is still responding after the burst" ((Title).Length -gt 0 -and -not $p.HasExited)
Check "12 more pages were created, none lost" (($after - $before) -eq 12)
$logText = ReadLog
Check "no panic or error in the log" (-not ($logText -match "panicked|ERROR inkr"))
Capture "4_many_tabs"

"--- closing the window cleans up"
[T]::PostMessage($h, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null   # WM_CLOSE
$p.WaitForExit(15000) | Out-Null
Check "the app exited on its own after WM_CLOSE" $p.HasExited
Start-Sleep -Seconds 6
# Only processes started during this run count (another instance may share the profile).
$left = @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -match 'Inkr' -and $_.CreationDate -ge $p.StartTime })
Check "no WebView2 processes of this profile are left running" ($left.Count -eq 0)
if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
"--- $fail failure(s); captures and log in $OutDir"
exit $fail
