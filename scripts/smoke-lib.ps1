# Shared helpers for smoke scripts. Message-only: everything is posted to this app's own windows;
# nothing moves the cursor, injects input or changes the user's keyboard state.
. (Join-Path $PSScriptRoot "window-find.ps1")
$OutDir = Join-Path $env:TEMP "inkr-smoke"
New-Item -ItemType Directory -Force $OutDir | Out-Null
Add-Type @"
using System; using System.Collections.Generic; using System.Text; using System.Runtime.InteropServices;
public class W {
  public delegate bool Cb(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x,int y,int w,int hh,uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr h, Cb cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(Cb cb, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential)] public struct GuiInfo { public int cbSize, flags; public IntPtr hwndActive, hwndFocus, hwndCapture, hwndMenuOwner, hwndMoveSize, hwndCaret; public Rect rcCaret; }
  [DllImport("user32.dll")] public static extern bool GetGUIThreadInfo(uint tid, ref GuiInfo g);
  // The active window of the thread that owns h (zero when it has none).
  public static IntPtr ActiveOf(IntPtr h) {
    uint pid; uint tid = GetWindowThreadProcessId(h, out pid);
    var g = new GuiInfo(); g.cbSize = Marshal.SizeOf(g);
    return GetGUIThreadInfo(tid, ref g) ? g.hwndActive : IntPtr.Zero;
  }
  public static List<IntPtr> Children(IntPtr root) {
    var all = new List<IntPtr>();
    EnumChildWindows(root, (h, l) => { all.Add(h); return true; }, IntPtr.Zero);
    return all;
  }
  // Visible top-level windows of one process.
  public static List<IntPtr> TopLevel(uint pid) {
    var all = new List<IntPtr>();
    EnumWindows((h, l) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) all.Add(h); return true; }, IntPtr.Zero);
    return all;
  }
  public static string ClassOf(IntPtr h) { var s = new StringBuilder(256); GetClassName(h, s, 256); return s.ToString(); }
  public static string TitleOf(IntPtr h) { var s = new StringBuilder(512); GetWindowText(h, s, 512); return s.ToString(); }
}
"@
[W]::SetProcessDPIAware() | Out-Null

$script:fail = 0
function Check($label, $ok) { if ($ok) { "  PASS  $label" } else { "  FAIL  $label"; $script:fail++ } }

# Starts the debug build with the test hook, parked off-screen without activating it.
function Start-App($name, $exe = (Join-Path $Repo "target\debug\inkr.exe")) {
  # Unique per run, so an instance left over from an earlier run is not driven by this one.
  $script:log = Join-Path $OutDir "$name-$PID.log"
  $script:commands = Join-Path $OutDir "$name-$PID.commands"
  Set-Content -Path $script:commands -Value $null -Encoding ascii
  # Light unless a script says otherwise (`$script:theme = ""` leaves it to the settings).
  if ($null -eq $script:theme) { $script:theme = "light" }
  $env:INKR_THEME = $script:theme
  $env:INKR_TEST_COMMANDS = $script:commands
  $env:RUST_LOG = "info,inkr=debug,inkr_engine=debug"
  # Scripted runs keep their own data (history, session, ...) apart from the user's; a script that
  # restarts the app keeps `$script:profileDir` to find its data again.
  if (-not $script:profileDir) { $script:profileDir = Join-Path $OutDir "inkr-profile-$PID-$(Get-Random)" }
  $env:INKR_PROFILE_DIR = $script:profileDir
  # `$script:appArgs` are command-line arguments for the start.
  if ($script:appArgs) { $script:app = Start-Process $exe -ArgumentList $script:appArgs -PassThru -RedirectStandardOutput $script:log }
  else { $script:app = Start-Process $exe -PassThru -RedirectStandardOutput $script:log }
  $env:INKR_PROFILE_DIR = $null
  $env:INKR_TEST_COMMANDS = $null
  # Park the window the moment it exists, so it is on screen (and in the user's way) only briefly.
  $script:h = Wait-MainWindow $script:app
  [W]::SetWindowPos($script:h, [IntPtr]::Zero, 5200, 100, 1280, 800, 0x0014) | Out-Null
  WaitLog "page ready" 30 | Out-Null
  # A window that is never made active (hidden desktop, no foreground change) still has to take typing.
  [W]::PostMessage($script:h, 0x6, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  [W]::PostMessage($script:h, 0x7, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Seconds 4
  [W]::SetWindowPos($script:h, [IntPtr]::Zero, 5200, 100, 1280, 800, 0x0014) | Out-Null
  Start-Sleep -Milliseconds 800
}

function Stop-App() {
  $text = ReadLog
  # GPUI itself logs errors while windows are torn down; only the app's own count.
  Check "no panic or app error in the log" (-not ($text -match "panicked|ERROR inkr"))
  [W]::PostMessage($script:h, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
  $script:app.WaitForExit(15000) | Out-Null
  Check "the app exits when its window closes" $script:app.HasExited
  if (-not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
}

function Finish() {
  "--- $($script:fail) failure(s); log in $($script:log)"
  exit $script:fail
}

function Pack($x, $y) { return [IntPtr](((($y -band 0xFFFF) -shl 16) -bor ($x -band 0xFFFF))) }
function Title() { return [W]::TitleOf($script:h) }
function WaitTitle($pattern, $seconds) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) { if ((Title) -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  Write-Host "        (waiting for '$pattern', the title is '$(Title)')"
  return $false
}

# Client coordinates in physical pixels (the scripts assume 100% scale).
function Hover($cx, $cy, $to = $script:h) {
  foreach ($i in 1..2) { [W]::PostMessage($to, 0x200, [IntPtr]0, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 150 }
}
function Click($cx, $cy, $to = $script:h) {
  Hover $cx $cy $to
  [W]::PostMessage($to, 0x201, [IntPtr]1, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 80
  [W]::PostMessage($to, 0x202, [IntPtr]0, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 500
}
function TypeText($text, $to = $script:h) { foreach ($c in $text.ToCharArray()) { [W]::PostMessage($to, 0x102, [IntPtr][int]$c, [IntPtr]1) | Out-Null; Start-Sleep -Milliseconds 25 } }
function Press($vk, $scan, $to = $script:h) {
  [W]::PostMessage($to, 0x100, [IntPtr]$vk, [IntPtr](1 -bor ($scan -shl 16))) | Out-Null; Start-Sleep -Milliseconds 60
  [W]::PostMessage($to, 0x101, [IntPtr]$vk, [IntPtr]([int64]0xC0000001 -bor ($scan -shl 16))) | Out-Null; Start-Sleep -Milliseconds 120
}
function Enter() { Press 0x0D 0x1C }
function Escape() { Press 0x1B 0x01 }

# A shortcut from the app's table, through the test hook.
function Send-Key($stroke) { Add-Content -Path $script:commands -Value $stroke -Encoding ascii; Start-Sleep -Milliseconds 600 }
# The focus event (which selects the old text) is handled on a later frame; on a desktop nobody looks at
# frames come slowly, so wait before typing or the first character gets selected and replaced.
function Focus-Omnibox() {
  Send-Key "ctrl-l"
  # A window nobody activated (a hidden desktop) may be treated as inactive and ignore keys such as
  # Enter; say again that it is active.
  [W]::PostMessage($script:h, 0x6, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  [W]::PostMessage($script:h, 0x7, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Milliseconds 1500
}

# The WebView2 window that receives the visible page's mouse input.
function Find-PageWindow() {
  foreach ($w in [W]::Children($script:h)) {
    if ([W]::IsWindowVisible($w) -and [W]::ClassOf($w) -eq "Chrome_RenderWidgetHostHWND") { return $w }
  }
  return $null
}

function ReadLog() {
  $fs = [System.IO.File]::Open($script:log, 'Open', 'Read', 'ReadWrite')
  try { $text = (New-Object System.IO.StreamReader $fs).ReadToEnd() } finally { $fs.Dispose() }
  return $text -replace ([string][char]27 + "\[[0-9;]*m"), ""
}
function LogCount($pattern) { return [regex]::Matches((ReadLog), $pattern).Count }
function WaitLog($pattern, $seconds = 5) { $end = (Get-Date).AddSeconds($seconds); while ((Get-Date) -lt $end) { if ((ReadLog) -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }; return $false }

# A picture of the window, taken by asking it to draw itself (works off-screen; read-only).
function Capture($name, $window = $script:h) {
  Add-Type -AssemblyName System.Drawing
  $r = New-Object W+Rect
  [W]::GetWindowRect($window, [ref]$r) | Out-Null
  $bitmap = New-Object System.Drawing.Bitmap ($r.Right - $r.Left), ($r.Bottom - $r.Top)
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $dc = $graphics.GetHdc()
  [W]::PrintWindow($window, $dc, 2) | Out-Null   # PW_RENDERFULLCONTENT
  $graphics.ReleaseHdc($dc); $graphics.Dispose()
  $path = Join-Path $OutDir "$name.png"
  $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png); $bitmap.Dispose()
  Write-Host "        (capture: $path)"
}

# Escape pressed in the visible page (posted to each of its windows until the title changes).
function Escape-InPage() {
  $before = Title
  foreach ($w in [W]::Children($script:h)) {
    if (-not [W]::IsWindowVisible($w) -or [W]::ClassOf($w) -ne "Chrome_WidgetWin_1") { continue }
    Press 0x1B 0x01 $w
    Start-Sleep -Milliseconds 700
    if ((Title) -ne $before) { return }
  }
}

# Presses at one point, moves with the button held, releases at another.
function Drag($fromX, $toX, $y) {
  Hover $fromX $y
  [W]::PostMessage($script:h, 0x201, [IntPtr]1, (Pack $fromX $y)) | Out-Null; Start-Sleep -Milliseconds 150
  foreach ($i in 1..12) {
    $x = [int]($fromX + ($toX - $fromX) * $i / 12)
    [W]::PostMessage($script:h, 0x200, [IntPtr]1, (Pack $x $y)) | Out-Null; Start-Sleep -Milliseconds 120
  }
  [W]::PostMessage($script:h, 0x202, [IntPtr]0, (Pack $toX $y)) | Out-Null; Start-Sleep -Milliseconds 600
}
function MiddleOrRight($cx, $cy, $down, $up, $flag) {
  Hover $cx $cy
  [W]::PostMessage($script:h, $down, [IntPtr]$flag, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 80
  [W]::PostMessage($script:h, $up, [IntPtr]0, (Pack $cx $cy)) | Out-Null; Start-Sleep -Milliseconds 900
}
function RightClick($cx, $cy) { MiddleOrRight $cx $cy 0x204 0x205 2 }

# Popup windows (menus) of the app that are open now.
function Find-Popups() {
  $class = [W]::ClassOf($script:h)
  return @([W]::TopLevel([uint32]$script:app.Id) | Where-Object { $_ -ne $script:h -and [W]::ClassOf($_) -eq $class })
}
# Row $row (from 0) of a tab menu; separators sit above rows 4 and 7.
function Click-MenuRow($row) {
  $menu = (Find-Popups)[0]
  if (-not $menu) { Write-Host "        (no menu is open)"; return }
  $y = 1 + 6 + 36 * $row + 18
  if ($row -ge 4) { $y += 13 }
  if ($row -ge 7) { $y += 13 }
  Click 100 $y $menu
  if ((Find-Popups).Count -gt 0) { Write-Host "        (the menu is still open after clicking row $row)" }
}

# Asks the app to write what it and its database hold to the log; returns the `dump …` lines of the
# answer as one string.
function Dump() {
  $before = LogCount "dump history="
  Send-Key "dump"
  $end = (Get-Date).AddSeconds(5)
  while ((Get-Date) -lt $end -and (LogCount "dump history=") -le $before) { Start-Sleep -Milliseconds 150 }
  $lines = @((ReadLog) -split "`n" | Where-Object { $_ -match "dump (tabs|history)=" })
  return ($lines | Select-Object -Last 2) -join "`n"
}
function DumpNumber($name) { if ((Dump) -match "$name=(\d+)") { return [int]$Matches[1] } else { return -1 } }

# Quits the app the way a user does (closing its window) and starts it again on the same profile.
function Restart-App($name) {
  [W]::PostMessage($script:h, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
  $script:app.WaitForExit(20000) | Out-Null
  if (-not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  Start-Sleep -Seconds 3   # the engine's processes leave with it
  Start-App $name
}

# Old profile folders of earlier runs are not needed any more.
Get-ChildItem $OutDir, $env:TEMP -Directory -Filter "inkr-profile-*" -ErrorAction SilentlyContinue |
  Where-Object { $_.LastWriteTime -lt (Get-Date).AddHours(-3) } |
  ForEach-Object { Remove-Item $_.FullName -Recurse -Force -ErrorAction SilentlyContinue }

# Like Drag, but moving down or up the window at one x.
function DragVertical($x, $fromY, $toY) {
  Hover $x $fromY
  [W]::PostMessage($script:h, 0x201, [IntPtr]1, (Pack $x $fromY)) | Out-Null; Start-Sleep -Milliseconds 150
  foreach ($i in 1..12) {
    $y = [int]($fromY + ($toY - $fromY) * $i / 12)
    [W]::PostMessage($script:h, 0x200, [IntPtr]1, (Pack $x $y)) | Out-Null; Start-Sleep -Milliseconds 120
  }
  [W]::PostMessage($script:h, 0x202, [IntPtr]0, (Pack $x $toY)) | Out-Null; Start-Sleep -Milliseconds 600
}
