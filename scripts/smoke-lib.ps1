# Shared helpers for smoke scripts. Message-only: everything is posted to this app's own windows;
# nothing moves the cursor, injects input or changes the user's keyboard state.
$OutDir = Join-Path $env:TEMP "vbrowser-smoke"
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
function Start-App($name) {
  $exe = Join-Path $Repo "target\debug\vbrowser.exe"
  # Unique per run, so an instance left over from an earlier run is not driven by this one.
  $script:log = Join-Path $OutDir "$name-$PID.log"
  $script:commands = Join-Path $OutDir "$name-$PID.commands"
  Set-Content -Path $script:commands -Value $null -Encoding ascii
  $env:VBROWSER_THEME = "light"
  $env:VBROWSER_TEST_COMMANDS = $script:commands
  $env:RUST_LOG = "info,vbrowser=debug,vbrowser_engine=debug"
  $script:app = Start-Process $exe -PassThru -RedirectStandardOutput $script:log
  $env:VBROWSER_TEST_COMMANDS = $null
  Start-Sleep -Seconds 8
  $script:app.Refresh(); $script:h = $script:app.MainWindowHandle
  [W]::SetWindowPos($script:h, [IntPtr]::Zero, 5200, 100, 1280, 800, 0x0014) | Out-Null
  Start-Sleep -Milliseconds 800
}

function Stop-App() {
  $text = ReadLog
  Check "no panic or error in the log" (-not ($text -match "panicked|ERROR"))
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
function Focus-Omnibox() { Send-Key "ctrl-l" }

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
