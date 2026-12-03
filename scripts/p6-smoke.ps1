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
$env:INKR_SCRIPTLETS = Join-Path $PSScriptRoot "fixtures\scriptlets.json"

function ShieldState() {
  Send-Key "dump"
  Start-Sleep -Milliseconds 500
  return @((ReadLog) -split "`n" | Where-Object { $_ -match "dump shield=" }) | Select-Object -Last 1
}
# Another process the app started: `$suffix` is "<profile>" or "<profile>.private". Returns what is
# needed to drive it; `Use-Process` makes the shared helpers talk to it.
function Wait-Child($suffix, $skip = 0) {
  $log = "$($script:commands).$suffix.log"
  $pattern = "started another process pid=(\d+) args=\[[^\]]*\]"
  $end = (Get-Date).AddSeconds(15)
  do {
    Start-Sleep -Milliseconds 200
    $all = [regex]::Matches((ReadLog), $pattern)
  } while ($all.Count -le $skip -and (Get-Date) -lt $end)
  if ($all.Count -le $skip) { Write-Host "        (no process was started)"; return $null }
  $process = Get-Process -Id ([int]$all[$all.Count - 1].Groups[1].Value)
  $child = @{ app = $process; h = (Wait-MainWindow $process); log = $log; commands = "$($script:commands).$suffix" }
  Use-Process $child { WaitLog "page ready" 30 | Out-Null; Start-Sleep -Seconds 1 }
  return $child
}
function Use-Process($child, [scriptblock]$body) {
  $saved = @($script:app, $script:h, $script:log, $script:commands)
  $script:app, $script:h, $script:log, $script:commands = $child.app, $child.h, $child.log, $child.commands
  try { & $body } finally { $script:app, $script:h, $script:log, $script:commands = $saved }
}
function Close-Child($child) {
  [W]::PostMessage($child.h, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
  $child.app.WaitForExit(20000) | Out-Null
  if (-not $child.app.HasExited) { Stop-Process -Id $child.app.Id -Force; return $false }
  return $true
}
# Row $row (from 0) of the browser menu; `$above` separators sit above it.
function Open-MenuRow($row, $above) {
  Click 1245 71
  $menu = (Find-Popups)[0]
  if (-not $menu) { Write-Host "        (no menu is open)"; return }
  Click 100 (1 + 6 + 36 * $row + 18 + 13 * $above) $menu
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

  "--- 6.3 generic hiding and scriptlets"
  Send-Key "go $base/generic"
  Check "rules for every site hide by class and id, also what appears later" (WaitTitle "^generic ad=0 banner=0 late=0 content=40" 20)
  Send-Key "go $base/scriptlet"
  Check "a scriptlet runs before the page's first script" (WaitTitle "^scriptlet early=1" 20)
  Send-Key "go http://127.0.0.1:$port/scriptlet"
  Check "and only on the sites its rule names" (WaitTitle "^scriptlet early=0" 20)
  Send-Key "go $base/ads"
  Check "back on the ads page" (WaitTitle "^ads script=0 image=0 frame=0 box=0" 20)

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

  "--- 6.6 private windows"
  Send-Key "go $base/login?as=normal"
  Check "signing in as the normal user" (WaitTitle "^signed in" 15)
  Start-Sleep -Seconds 1
  $history = DumpNumber "history"
  Send-Key "ctrl-shift-n"
  $private = Wait-Child "Default.private"
  Check "Ctrl+Shift+N starts a private window" ($null -ne $private)
  Use-Process $private {
    Check "it says so in its title" (WaitTitle "Inkr \(Private\)" 10)
    Send-Key "go $base/who"
    Check "it does not see the normal login" (WaitTitle "^who \[\]" 15)
    Send-Key "go $base/login?as=secret"
    Check "it can sign in by itself" (WaitTitle "^signed in" 15)
    Send-Key "go $base/who"
    Check "and stays signed in while open" (WaitTitle "^who \[user=secret\]" 15)
    Capture "p6-private"
  }
  Check "closing it ends its process" (Close-Child $private)
  Send-Key "go $base/who"
  Check "the normal window is still the normal user" (WaitTitle "^who \[user=normal\]" 15)
  Start-Sleep -Seconds 1
  Check "the private visits are not in the history (only /who was added)" ((DumpNumber "history") -eq ($history + 1))
  Send-Key "ctrl-shift-n"
  $private = Wait-Child "Default.private" 1
  Use-Process $private {
    Send-Key "go $base/who"
    Check "a new private window has none of the old private cookies" (WaitTitle "^who \[\]" 15)
  }
  Close-Child $private | Out-Null

  "--- 6.5 profiles"
  Open-MenuRow 3 1   # New profile (below New window, New private window, Default)
  $second = Wait-Child "profile-2" 2
  Check "New profile starts a process for it" ($null -ne $second)
  Use-Process $second {
    Check "its title names it" (WaitTitle "Inkr \(Profile 2\)" 10)
    Send-Key "go $base/who"
    Check "it does not see the first profile's login" (WaitTitle "^who \[\]" 15)
    Send-Key "go $base/login?as=other"
    Check "it signs in" (WaitTitle "^signed in" 15)
    Start-Sleep -Seconds 1
    Check "it has a history of its own" ((DumpNumber "history") -eq 2)
    Capture "p6-profile"
  }
  Capture "p6-two-profiles"
  Send-Key "go $base/who"
  Check "the first profile keeps its own login" (WaitTitle "^who \[user=normal\].*\(Default\)" 15)
  Close-Child $second | Out-Null

  "--- 6.7 clear browsing data"
  Send-Key "go $base/who"
  Check "signed in before clearing" (WaitTitle "^who \[user=normal\]" 15)
  Start-Sleep -Seconds 1
  Send-Key "ctrl-shift-delete"
  Check "Ctrl+Shift+Delete opens the page" (WaitTitle "^Clear browsing data" 5)
  Start-Sleep -Seconds 1
  Capture "p6-clear"
  Click 420 477   # Clear data: the last hour, history, cookies and cache
  Check "the engine finishes clearing" (WaitLog "browsing data cleared" 30)
  Start-Sleep -Seconds 1
  Capture "p6-cleared"
  Check "the history is empty" ((DumpNumber "history") -eq 0)
  Send-Key "go $base/who"
  Check "the login is gone" (WaitTitle "^who \[\]" 15)

  "--- the switch for blocking as a whole"
  Send-Key "go $base/ads"
  Check "blocked to begin with" (WaitTitle "^ads script=0 image=0 frame=0 box=0" 20)
  Open-MenuRow 9 3   # Block ads and trackers
  Check "switched off, the page reloads with everything on it" (WaitTitle "^ads script=1 image=1 frame=1 box=80" 20)
  Send-Key "go $base/scriptlet"
  Check "scriptlets are off too" (WaitTitle "^scriptlet early=0" 20)
  Send-Key "go $base/ads"
  WaitTitle "^ads script=1" 20 | Out-Null
  Capture "p6-before-switch"
  Click 1085 71   # the shield sits further left: the profile chip is there by now
  Capture "p6-shield-off" (Find-Popups)[0]
  Click 100 74 (Find-Popups)[0]
  Check "the shield can switch it on again" (WaitTitle "^ads script=0 image=0 frame=0 box=0" 20)

  "--- 6.8 link trackers"
  Send-Key "go $base/two?utm_source=x"
  Check "the page loads" (WaitTitle "^two " 15)
  Start-Sleep -Seconds 1
  Check "tracking parameters are left alone unless asked for" ((Dump) -match "/two\?utm_source=x")
  Check "the shield starts again from nothing" ((ShieldState) -match "blocked: 0")
  Open-MenuRow 10 3   # the last row: Remove link trackers
  Start-Sleep -Milliseconds 500
  Send-Key "go $base/who?utm_source=x&fbclid=y&keep=1"
  Check "once asked, the page loads" (WaitTitle "^who " 15)
  Start-Sleep -Seconds 1
  Check "the tracking parameters are removed, the rest stays" ((Dump) -match "/who\?keep=1")
  Stop-App
} finally {
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing | Out-Null } catch {}
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  # Processes the app started (private windows, profiles) must not outlive a failed run: one would
  # keep the output file open.
  Get-CimInstance Win32_Process -Filter "Name='inkr.exe'" |
    Where-Object { $_.ExecutablePath -like "$Repo\target\debug\*" -and $_.CommandLine -match "--profile" } |
    ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
  $env:INKR_FILTER_LISTS = $null
  $env:INKR_SCRIPTLETS = $null
}
Finish
