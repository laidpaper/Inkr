# Frame cost of the window with many tabs (P4 4.6; budget: under 8 ms during tab strip use).
# Opens N tabs that have no page (so only the strip grows), then switches tabs and scrolls the
# strip for a while and prints the app's own frame statistics. Needs the release build with the
# hook: cargo build --release --features test-hook. Message-only, like the other scripts.
#
#   powershell -ExecutionPolicy Bypass -File scripts\ui-perf.ps1 -Tabs 200
param([int]$Tabs = 50)
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")
$exe = Join-Path $Repo "target\release\inkr.exe"
$logDir = Join-Path $env:LOCALAPPDATA "Inkr\logs"
$logFile = Get-ChildItem $logDir -Filter "inkr.log*" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$offset = if ($logFile) { $logFile.Length } else { 0 }
$logName = if ($logFile) { $logFile.Name } else { "" }
function RunLog() {
  $file = Get-ChildItem $logDir -Filter "inkr.log*" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  $from = if ($file.Name -eq $logName) { $offset } else { 0 }
  $fs = [System.IO.File]::Open($file.FullName, 'Open', 'Read', 'ReadWrite')
  try { $null = $fs.Seek($from, 'Begin'); return (New-Object System.IO.StreamReader $fs).ReadToEnd() } finally { $fs.Dispose() }
}
$script:commands = Join-Path $OutDir "uiperf.commands"
Set-Content -Path $script:commands -Value $null -Encoding ascii
$env:INKR_TEST_COMMANDS = $script:commands; $env:INKR_THEME = "light"; $env:RUST_LOG = "info"
# Scripted runs keep their own data (history, session, ...) apart from the user's.
$env:INKR_PROFILE_DIR = Join-Path $env:TEMP "inkr-profile-$PID"
$app = Start-Process $exe -PassThru
$env:INKR_PROFILE_DIR = $null
$env:INKR_TEST_COMMANDS = $null
try {
  $end = (Get-Date).AddSeconds(30)
  do { Start-Sleep -Milliseconds 50; $app.Refresh(); $script:h = $app.MainWindowHandle } while ($script:h -eq [IntPtr]::Zero -and (Get-Date) -lt $end)
  [W]::SetWindowPos($script:h, [IntPtr]::Zero, 5200, 100, 1280, 800, 0x0014) | Out-Null
  Start-Sleep -Seconds 3
  # One line per command, written at once: the hook reads them in order.
  Add-Content -Path $script:commands -Encoding ascii -Value (@(1..$Tabs | ForEach-Object { "restore http://localhost:1/$_" }))
  Start-Sleep -Seconds ([Math]::Max(3, [int]($Tabs / 40)))
  $null = RunLog   # (settle)
  $mark = ([regex]::Matches((RunLog), "frame_stats")).Count
  # Tab switches, and the wheel over the strip, for about 20 seconds.
  foreach ($i in 1..80) {
    Add-Content -Path $script:commands -Encoding ascii -Value "ctrl-tab"
    if ($i % 4 -eq 0) { [W]::PostMessage($script:h, 0x20A, [IntPtr](-120 * 3 -shl 16), (Pack 5500 126)) | Out-Null }
    Start-Sleep -Milliseconds 250
  }
  Start-Sleep -Seconds 3
  $stats = @([regex]::Matches((RunLog), "frame_stats frames=(\d+) mean_ms=([\d.]+) worst_ms=([\d.]+)") | Select-Object -Skip $mark)
  $frames = ($stats | ForEach-Object { [int]$_.Groups[1].Value } | Measure-Object -Sum).Sum
  $mean = ($stats | ForEach-Object { [double]$_.Groups[2].Value * [int]$_.Groups[1].Value } | Measure-Object -Sum).Sum / [Math]::Max(1, $frames)
  $worst = ($stats | ForEach-Object { [double]$_.Groups[3].Value } | Measure-Object -Maximum).Maximum
  "{0} tabs: {1} frames, mean {2:N2} ms, worst {3:N2} ms" -f $Tabs, $frames, $mean, $worst
} finally {
  if ($app -and -not $app.HasExited) {
    [W]::PostMessage($script:h, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
    $app.WaitForExit(20000) | Out-Null
    if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }
  }
}
