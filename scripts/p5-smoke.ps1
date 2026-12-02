# Smoke test for P5 (history, bookmarks, sessions, suggestions, per-site zoom). Message-only like
# the other scripts, on a profile folder of its own (INKR_PROFILE_DIR), with pages from the local
# fixture server. Needs a debug build and no other Inkr running.
#
#   powershell -ExecutionPolicy Bypass -File scripts\p5-smoke.ps1
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")

$port = 8936
$serverLog = Join-Path $OutDir "p5-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
Start-Sleep -Seconds 2

try {
  Start-App "p5"

  "--- 5.3 history"
  Focus-Omnibox; TypeText "$base/one"; Enter
  Check "page one loads" (WaitTitle "^one " 20)
  Focus-Omnibox; TypeText "$base/two"; Enter
  Check "page two loads" (WaitTitle "^two " 15)
  Focus-Omnibox; TypeText "$base/find"; Enter
  Check "the find page loads" (WaitTitle "^find " 15)
  Start-Sleep -Seconds 1
  Check "visits are recorded (3 addresses)" ((DumpNumber "history") -eq 3)
  Check "the newest is first" ((Dump) -match 'first=Some\("http://localhost:8936/find"\)')

  Send-Key "ctrl-h"
  Check "Ctrl+H opens the history page in a tab" (WaitTitle "^History" 5)
  Start-Sleep -Seconds 1
  Capture "p5-history"
  Check "it is a tab, not a page: the other tabs are still there" ((Dump) -match "inkr://history")
  Send-Key "ctrl-h"
  Check "Ctrl+H again does not open a second one" (((Dump) -split "inkr://history").Count -eq 2)

  # Client coordinates of the page's parts (window 1264 wide; column 720 centred).
  Click 400 217
  TypeText "two"
  Check "searching narrows the list to what matches (1 row)" (WaitLog 'history page loaded query=two rows=1' 8)
  Capture "p5-history-search"
  Click 957 359   # the delete button of the first row
  Start-Sleep -Milliseconds 800
  Check "deleting an entry removes it from the database" ((DumpNumber "history") -eq 2)
  Click 604 268   # Clear all history
  Start-Sleep -Milliseconds 800
  Check "Clear all history empties it" ((DumpNumber "history") -eq 0)
  Capture "p5-history-empty"

  Stop-App
} finally {
  if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force }
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing -TimeoutSec 3 | Out-Null } catch {}
  Start-Sleep -Milliseconds 300
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
}
Finish
