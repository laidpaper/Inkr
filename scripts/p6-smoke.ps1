# Smoke test for P6 (content blocking, per-site control, profiles, private windows, clearing data).
# Message-only like the other scripts, with local pages and a local filter list (nothing is
# downloaded). Needs a debug build and no other Inkr running.
#
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 p6-smoke
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")

$port = 8937
$serverLog = Join-Path $OutDir "p6-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
Start-Sleep -Seconds 2
$env:INKR_FILTER_LISTS = Join-Path $PSScriptRoot "fixtures\filters.txt"

function ShieldState() {
  Send-Key "dump"
  Start-Sleep -Milliseconds 500
  return @((ReadLog) -split "`n" | Where-Object { $_ -match "dump shield=" }) | Select-Object -Last 1
}
function Requests($path) { return @(Get-Content $serverLog | Where-Object { $_ -match "^GET $path " }).Count }

try {
  Start-App "p6"

  "--- 6.1 the filters"
  Check "they are compiled" (WaitLog "perf filters_compiled" 20)

  "--- 6.2 / 6.3 blocking and hiding"
  Send-Key "go $base/ads"
  Check "the page loads: its tracker script did not run, the ad box is hidden" (WaitTitle "^ads script=0 image=0 frame=0 box=0" 20)
  Start-Sleep -Seconds 1
  Check "the blocked requests never reached the server" ((Requests "/ads/tracker.js") -eq 0 -and (Requests "/banner/1.png") -eq 0 -and (Requests "/ads/frame") -eq 0)
  Check "what is not listed was fetched" ((Requests "/ads/app.js") -eq 1)
  $state = ShieldState
  Check "the shield counts 3 refused requests" ($state -match "on: true, blocked: 3")
  Capture "p6-blocked"

  "--- 6.4 per-site control"
  # The shield sits left of the star; its menu has a summary, a separator and the switch.
  Click 1155 71
  Check "the shield opens a menu" ((Find-Popups).Count -eq 1)
  Capture "p6-shield-menu" (Find-Popups)[0]
  Click 100 74 (Find-Popups)[0]
  Check "switching blocking off reloads the page with everything on it" (WaitTitle "^ads script=1 image=1 frame=1 box=80" 20)
  Start-Sleep -Seconds 1
  Check "the shield says it is off" ((ShieldState) -match "on: false, blocked: 0")
  Capture "p6-allowed"
  Send-Key "go http://127.0.0.1:$port/ads"
  Check "another site is still filtered" (WaitTitle "^ads script=0 image=0 frame=0 box=0" 20)
  Restart-App "p6"
  Send-Key "go $base/ads"
  Check "the choice survives a restart" (WaitTitle "^ads script=1 image=1 frame=1 box=80" 20)
  Check "the second start loads the cached filters" (WaitLog "perf filters_cache_loaded" 10)
  Click 1155 71
  Click 100 74 (Find-Popups)[0]
  Check "and blocking can be switched on again" (WaitTitle "^ads script=0 image=0 frame=0 box=0" 20)

  "--- tracking parameters are left alone unless asked for"
  Send-Key "go $base/two?utm_source=x"
  Check "the page loads" (WaitTitle "^two " 15)
  Check "the shield starts again from nothing" ((ShieldState) -match "blocked: 0")

  Stop-App
} finally {
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing | Out-Null } catch {}
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  $env:INKR_FILTER_LISTS = $null
}
Finish
