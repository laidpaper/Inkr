# Smoke test for P7 (downloads, permissions, certificate warnings, sign-in, popups). Message-only
# like the other scripts, with local pages; downloads go to a folder of the run's own. Needs a debug
# build and no other Inkr running.
#
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 p7-smoke
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")

$port = 8941
$serverLog = Join-Path $OutDir "p7-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\p7-server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
Start-Sleep -Seconds 2
$dl = Join-Path $OutDir "p7-downloads-$PID"
Remove-Item $dl -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $dl | Out-Null
$env:INKR_DOWNLOAD_DIR = $dl

function Size($name) { $f = Join-Path $dl $name; if (Test-Path $f) { return (Get-Item $f).Length } else { return -1 } }
# Bytes on disk in the download folder, finished or not.
function Bytes() { return [long](Get-ChildItem $dl -File -Force -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum }
function States($state) { return LogCount "download changed id=\d+ state=`"$state`"" }
function WaitState($state, $count, $seconds = 20) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) { if ((States $state) -ge $count) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
# The bar's buttons (1280x800 window): first slot, second slot, show in folder, all, close.
$BarY = 772
function Bar-First() { Click 848 $BarY }
function Bar-Second() { Click 936 $BarY }
function Bar-Reveal() { Click 1044 $BarY }
function Bar-All() { Click 1172 $BarY }
function Bar-Close() { Click 1254 $BarY }

try {
  Start-App "p7"

  "--- 7.1 downloads"
  Send-Key "go $base/page"
  Check "the page loads" (WaitTitle "^dl page" 20)
  Send-Key "go $base/file/big.bin?mb=12&ms=60"
  Check "the download starts without a question" (WaitLog "download started" 20)
  Start-Sleep -Seconds 2
  Capture "p7-download-running"
  Bar-First
  Check "Pause pauses it" (WaitState "paused" 1 10)
  Start-Sleep -Seconds 2
  $before = Bytes
  Start-Sleep -Seconds 3
  Check "no more bytes arrive while paused ($before of $(12MB))" ((Bytes) -eq $before -and $before -lt 12MB)
  Capture "p7-download-paused"
  Bar-First
  Check "Resume takes it up again" (WaitState "running" 1 10)
  Check "it completes" (WaitState "completed" 1 60)
  Check "the whole file is in the folder under its own name" ((Size "big.bin") -eq 12MB)
  Capture "p7-download-done"
  Bar-Reveal
  Check "Show in folder works" (WaitLog "would show in folder path=.*big\.bin" 5)
  Bar-Second
  Check "Open works" (WaitLog "would open path=.*big\.bin" 5)

  Send-Key "go $base/file/big.bin?mb=1&ms=0"
  Check "a second file of the same name is numbered" (WaitState "completed" 2 30)
  Check "and the first is untouched" ((Size "big (1).bin") -eq 1MB -and (Size "big.bin") -eq 12MB)

  "--- a download and its tab"
  Send-Key "ctrl-t"
  Send-Key "go $base/file/closing.bin?mb=6&ms=60"
  WaitLog "download started .*closing\.bin" 20 | Out-Null
  Start-Sleep -Seconds 1
  Send-Key "ctrl-w"
  Check "closing the tab does not stop its download" (WaitState "completed" 3 40)
  Check "the file is whole" ((Size "closing.bin") -eq 6MB)

  Send-Key "go $base/file/unwanted.bin?mb=20&ms=100"
  WaitLog "download started .*unwanted\.bin" 20 | Out-Null
  Start-Sleep -Seconds 1
  Bar-Second
  Check "Cancel cancels it" (WaitState "cancelled" 1 10)
  Start-Sleep -Seconds 2
  Check "and no file is left" ((Size "unwanted.bin") -eq -1)
  Bar-Close
  Start-Sleep -Milliseconds 500
  Capture "p7-bar-closed"

  "--- the page of downloads"
  Send-Key "ctrl-j"
  Check "Ctrl+J opens it" (WaitTitle "^Downloads" 5)
  Start-Sleep -Seconds 1
  Capture "p7-downloads-page"
  Send-Key "ctrl-w"
  Send-Key "go $base/file/cut.bin?mb=40&ms=100"
  WaitLog "download started .*cut\.bin" 20 | Out-Null
  Start-Sleep -Seconds 1
  Copy-Item $script:log "$($script:log).first" -Force
  Restart-App "p7"
  Send-Key "ctrl-j"
  Check "after a restart the list is still there" (WaitTitle "^Downloads" 5)
  Start-Sleep -Seconds 1
  Capture "p7-downloads-restart"
  Send-Key "dump"
  Check "with the unfinished one marked" (WaitLog "dump downloads=5 interrupted=1" 5)
  Send-Key "ctrl-w"

  "--- ask where to save"
  Click 1245 71
  $menu = (Find-Popups)[0]
  Capture "p7-menu" $menu
  # The last row of the menu.
  $r = New-Object W+Rect
  [W]::GetWindowRect($menu, [ref]$r) | Out-Null
  Click 100 ($r.Bottom - $r.Top - 1 - 6 - 18) $menu
  Start-Sleep -Milliseconds 500
  Send-Key "go $base/file/asked.bin?mb=1&ms=0"
  $dialog = $null
  $end = (Get-Date).AddSeconds(15)
  while (-not $dialog -and (Get-Date) -lt $end) {
    Start-Sleep -Milliseconds 300
    $dialog = @([W]::TopLevel([uint32]$script:app.Id) | Where-Object { [W]::ClassOf($_) -eq "#32770" })[0]
  }
  Check "the system's save dialog opens" ($null -ne $dialog)
  if ($dialog) {
    Check "nothing is saved while it is open" ((Size "asked.bin") -eq -1)
    [W]::PostMessage($dialog, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
    Check "closing it drops the download" (WaitLog "download not wanted" 10)
  }
  Stop-App
} finally {
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing | Out-Null } catch {}
  Start-Sleep -Milliseconds 500
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  Remove-Item $dl -Recurse -Force -ErrorAction SilentlyContinue
  $env:INKR_DOWNLOAD_DIR = $null
}
Finish
