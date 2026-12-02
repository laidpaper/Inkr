# One performance run: starts the RELEASE build, opens N tabs of ordinary-sized local pages (the
# first in front, the rest behind), lets it settle, then prints memory and the timings the app
# logged. Message-only like the smoke scripts: it never touches your mouse or keyboard.
#
#   cargo build --release --features test-hook
#   powershell -ExecutionPolicy Bypass -File scripts\perf-run.ps1 -Tabs 10
#
# `-Tabs 50` needs several GB of free memory; the run stops opening tabs below -MinFreeMB.
# Appends one markdown table row to plan/notes/perf-runs.md unless -NoRecord is given.
param(
  [int]$Tabs = 1,
  [int]$SettleSeconds = 20,
  [int]$MinFreeMB = 1200,
  [string]$Label = "",
  # Keep the app idle this long after the run, printing memory every five minutes.
  [int]$IdleMinutes = 0,
  [switch]$NoRecord
)
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")
. (Join-Path $PSScriptRoot "measure-mem.ps1")

$exe = Join-Path $Repo "target\release\inkr.exe"
if (-not (Test-Path $exe)) { throw "Build first: cargo build --release --features test-hook" }
$logDir = Join-Path $env:LOCALAPPDATA "Inkr\logs"
function FreeMB() { return [int]((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1KB) }

$port = 8933
$serverLog = Join-Path $OutDir "perf-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
Start-Sleep -Seconds 2

# Release builds log to a file; remember where it ends so only this run's lines are read.
$logFile = Get-ChildItem $logDir -Filter "inkr.log*" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$offset = if ($logFile) { $logFile.Length } else { 0 }
$logName = if ($logFile) { $logFile.Name } else { "" }
function RunLog() {
  $file = Get-ChildItem $logDir -Filter "inkr.log*" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
  $fs = [System.IO.File]::Open($file.FullName, 'Open', 'Read', 'ReadWrite')
  # A log file of a new day starts from the beginning.
  $from = if ($file.Name -eq $logName) { $offset } else { 0 }
  try { $null = $fs.Seek($from, 'Begin'); $text = (New-Object System.IO.StreamReader $fs).ReadToEnd() } finally { $fs.Dispose() }
  return $text
}
function Timing($name) { $m = [regex]::Matches((RunLog), "perf $name ms=([\d.]+)"); return @($m | ForEach-Object { [double]$_.Groups[1].Value }) }

$commands = Join-Path $OutDir "perf.commands"
Set-Content -Path $commands -Value $null -Encoding ascii
$env:INKR_TEST_COMMANDS = $commands
$env:INKR_THEME = "light"
$env:RUST_LOG = "info,inkr_engine=info"
# Scripted runs keep their own data (history, session, ...) apart from the user's.
$env:INKR_PROFILE_DIR = Join-Path $env:TEMP "inkr-profile-$PID"
$script:app = Start-Process $exe -PassThru
$env:INKR_PROFILE_DIR = $null
$env:INKR_TEST_COMMANDS = $null
$script:commands = $commands

try {
  $end = (Get-Date).AddSeconds(30)
  do { Start-Sleep -Milliseconds 50; $app.Refresh(); $script:h = $app.MainWindowHandle } while ($script:h -eq [IntPtr]::Zero -and (Get-Date) -lt $end)
  [W]::SetWindowPos($script:h, [IntPtr]::Zero, 5200, 100, 1280, 800, 0x0014) | Out-Null
  Start-Sleep -Seconds 3
  $idle = Get-MemorySnapshot $app.Id

  Focus-Omnibox; TypeText "$base/p/1"; Enter
  $opened = 1
  foreach ($n in @(2..$Tabs | Where-Object { $Tabs -ge 2 })) {
    if ((FreeMB) -lt $MinFreeMB) { "  (only $((FreeMB)) MB free: stopping at $opened tabs)"; break }
    Send-Key "open $base/p/$n"
    $opened++
    Start-Sleep -Milliseconds 250
  }
  $ready = $false
  $end = (Get-Date).AddSeconds(120)
  while ((Get-Date) -lt $end -and -not $ready) {
    Start-Sleep -Seconds 2
    $ready = ([regex]::Matches((RunLog), "page ready").Count -ge $opened)
  }
  Start-Sleep -Seconds $SettleSeconds
  $snapshot = Get-MemorySnapshot $app.Id

  if ($IdleMinutes -gt 0) {
    "== idle for $IdleMinutes minutes, memory every 5 (tab $opened open, one in front)"
    $until = (Get-Date).AddMinutes($IdleMinutes)
    while ((Get-Date) -lt $until) {
      Start-Sleep -Seconds 300
      $now = Get-MemorySnapshot $app.Id
      $eng = @($now | Where-Object Group -eq "engine"); $renderers = @($eng | Where-Object Kind -eq "renderer")
      "  {0}  engine working set {1,7:N0} MB  private {2,7:N0} MB  ({3} renderers, {4} processes)" -f (Get-Date -Format "HH:mm"),
        ($eng | Measure-Object WorkingSetMB -Sum).Sum, ($eng | Measure-Object PrivateMB -Sum).Sum, $renderers.Count, $eng.Count
    }
    $snapshot = Get-MemorySnapshot $app.Id
  }
  # Tab switches: a few, front to back.
  foreach ($i in 1..6) { Send-Key "ctrl-tab"; Start-Sleep -Milliseconds 700 }
  Send-Key "ctrl-1"; Start-Sleep -Milliseconds 700

  "== $Tabs tab(s) requested, $opened opened, free memory now $((FreeMB)) MB"
  Show-MemorySnapshot $snapshot
  $startup = Timing "startup"; $env_ = Timing "env_ready"; $first = Timing "first_page_load"
  $ui = Timing "tab_switch_ui"; $frame = Timing "tab_switch_frame"
  "startup (main -> first frame) ms:    $($startup -join ', ')"
  "env_ready (from host creation) ms:   $($env_ -join ', ')"
  "first page, load time ms:      $($first -join ', ')"
  "tab switch, UI work ms:              $(($ui | ForEach-Object { '{0:N1}' -f $_ }) -join ', ')"
  "tab switch, until the frame ms:      $(($frame | ForEach-Object { '{0:N1}' -f $_ }) -join ', ')"
  "idle app before any tab: working set {0:N1} MB, private {1:N1} MB" -f
    (($idle | Where-Object Group -eq 'app' | Measure-Object WorkingSetMB -Sum).Sum),
    (($idle | Where-Object Group -eq 'app' | Measure-Object PrivateMB -Sum).Sum)

  if (-not $NoRecord) {
    $appRows = @($snapshot | Where-Object Group -eq 'app'); $engRows = @($snapshot | Where-Object Group -eq 'engine')
    $line = "| {0} | {1} | {2:N0} | {3:N0} | {4:N0} | {5:N0} | {6} | {7} | {8} |" -f $Label, $opened,
      ($appRows | Measure-Object WorkingSetMB -Sum).Sum, ($appRows | Measure-Object PrivateMB -Sum).Sum,
      ($engRows | Measure-Object WorkingSetMB -Sum).Sum, ($engRows | Measure-Object PrivateMB -Sum).Sum,
      $engRows.Count, (($startup | Select-Object -First 1) -as [string]), (($ui | Measure-Object -Maximum).Maximum -as [string])
    $record = Join-Path $Repo "plan\notes\perf-runs.md"
    if (-not (Test-Path $record)) {
      Set-Content $record -Encoding utf8 -Value @(
        "# Performance runs (``scripts/perf-run.ps1``)", "",
        "| Label | Tabs | App WS MB | App private MB | Engine WS MB | Engine private MB | Engine procs | Startup ms | Worst tab-switch UI ms |",
        "|---|---|---|---|---|---|---|---|---|")
    }
    Add-Content $record -Encoding utf8 -Value $line
    "recorded in $record"
  }
} finally {
  if ($app -and -not $app.HasExited) {
    [W]::PostMessage($script:h, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
    $app.WaitForExit(20000) | Out-Null
    if (-not $app.HasExited) { Stop-Process -Id $app.Id -Force }
  }
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing -TimeoutSec 3 | Out-Null } catch {}
  Start-Sleep -Milliseconds 300
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
}
