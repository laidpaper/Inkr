# Smoke test for tab lifecycle (P4 4.2, 4.3): background tabs are suspended, then discarded, come
# back when activated, a tab playing sound is left alone, and restored tabs have no page until
# they are used. Message-only like the other smoke scripts; shortened timers (see
# crates/app/src/test_hook.rs) so it does not wait fifteen minutes.
#
#   powershell -ExecutionPolicy Bypass -File scripts\lifecycle-smoke.ps1
#
# Needs a debug build and no other V-Browser running (it counts the engine's renderer processes).
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")

$port = 8935
$serverLog = Join-Path $OutDir "lifecycle-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
function Renderers() {
  return @(Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" |
    Where-Object { $_.CommandLine -match 'VBrowser' -and $_.CommandLine -match '--type=renderer' }).Count
}
function Count($pattern) { return LogCount $pattern }
function WaitCount($pattern, $n, $seconds) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) { if ((Count $pattern) -ge $n) { return $true }; Start-Sleep -Milliseconds 300 }
  Write-Host "        (waiting for $n x '$pattern', saw $(Count $pattern))"
  return $false
}

try {
  # Suspend after 4 s hidden, discard after 14 s; look every second.
  $env:VBROWSER_LIFECYCLE = "tick=1,suspend=4,discard=14"
  Start-App "lifecycle"
  $env:VBROWSER_LIFECYCLE = $null
  $pagesAtStart = Count "page ready"

  "--- tabs behind the front one are suspended, then discarded"
  Focus-Omnibox; TypeText "$base/p/1"; Enter
  Check "tab 1 loads" (WaitTitle "^p1 " 20)
  foreach ($n in 2..4) { Send-Key "open $base/p/$n" }
  Check "three background tabs get pages" (WaitCount "page ready" ($pagesAtStart + 3) 20)
  Start-Sleep -Seconds 4   # let them load
  $renderersBefore = Renderers
  "  renderer processes with four live tabs: $renderersBefore"
  Check "after a few seconds hidden, each background tab is suspended" (WaitCount "page suspend finished tab=\S+ on=true" 3 15)
  Check "the front tab was not touched" ((Count "lifecycle: suspend") -eq 3)

  Send-Key "ctrl-2"
  Check "a suspended tab shows its page again when activated" (WaitTitle "^p2 " 5)
  Check "(it was resumed)" (WaitLog "page resumed" 5)

  Check "tabs hidden for a long time are discarded" (WaitCount "lifecycle: discard" 2 30)
  Start-Sleep -Seconds 6
  $renderersAfter = Renderers
  "  renderer processes after the discards: $renderersAfter"
  Check "their renderer processes are gone" ($renderersAfter -lt $renderersBefore)
  Capture "lifecycle-dimmed"

  $pages = Count "page ready"
  Send-Key "ctrl-3"
  Check "activating a discarded tab loads it again" (WaitTitle "^p3 " 15)
  Check "with a new page" ((Count "page ready") -gt $pages)

  "--- a tab playing sound is left alone"
  Send-Key "ctrl-t"; TypeText "$base/tone"; Enter; WaitTitle "^tone " 15 | Out-Null
  Click 300 300 (Find-PageWindow)
  Check "the tone starts" (WaitLog "page audio changed tab=\S+ on=true" 10)
  $discardsBefore = Count "lifecycle: discard"
  $suspendsBefore = Count "lifecycle: suspend"
  Send-Key "ctrl-1"
  Start-Sleep -Seconds 25
  $text = ReadLog
  $tone = [regex]::Matches($text, "page audio changed tab=TabId\((\d+)\) on=true") | Select-Object -Last 1 | ForEach-Object { $_.Groups[1].Value }
  $touched = [regex]::Matches($text, "lifecycle: (suspend|discard)[^\r\n]*TabId\($tone\)").Count
  Check "25 s in the background: the tone tab (id $tone) was neither suspended nor discarded" ($touched -eq 0)

  "--- restored tabs have no page until they are used"
  $pages = Count "page ready"
  $renderers = Renderers
  foreach ($n in 11..15) { Send-Key "restore $base/p/$n" }
  Start-Sleep -Seconds 3
  Check "five restored tabs create no pages" ((Count "page ready") -eq $pages)
  Check "and no renderer processes" ((Renderers) -le $renderers)
  Capture "lifecycle-restored"
  Send-Key "ctrl-9"   # the last tab
  Check "activating one loads it" (WaitTitle "^p15 " 15)
  Check "with exactly one new page" ((Count "page ready") -eq ($pages + 1))

  Stop-App
} finally {
  $env:VBROWSER_LIFECYCLE = $null
  if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force }
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing -TimeoutSec 3 | Out-Null } catch {}
  Start-Sleep -Milliseconds 300
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
}
Finish
