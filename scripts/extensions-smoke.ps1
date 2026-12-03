# Smoke test for browser extensions (ADR-010), with a small extension and filter list of our own
# (nothing is downloaded). The test extension refuses /ads/app.js; Inkr's list refuses
# /ads/tracker.js: the page's title says who is blocking. With INKR_UBOL_ZIP naming a downloaded
# uBlock Origin Lite archive, that is tried too (it needs the network). Needs a debug build and no
# other Inkr running:
#
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 extensions-smoke
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")

$port = 8942
$serverLog = Join-Path $OutDir "extensions-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
Start-Sleep -Seconds 2
$env:INKR_FILTER_LISTS = Join-Path $PSScriptRoot "fixtures\filters.txt"
$extension = Join-Path $PSScriptRoot "fixtures\extension"
$ours = "^probe tracker=0 app=1"      # Inkr is blocking
$theirs = "^probe tracker=1 app=0"    # the extension is

$script:visit = 0
function Probe($expected) { $script:visit++; Send-Key "go $base/probe?$($script:visit)"; return (WaitTitle $expected 20) }
function Listed($count, $before) {
  $end = (Get-Date).AddSeconds(20)
  while ((Get-Date) -lt $end -and (LogCount "extensions listed count=") -le $before) { Start-Sleep -Milliseconds 200 }
  $last = @([regex]::Matches((ReadLog), "extensions listed count=(\d+)")) | Select-Object -Last 1
  return ($last -and [int]$last.Groups[1].Value -eq $count)
}
function OpenPage() {
  $before = LogCount "extensions listed count="
  Send-Key "go inkr://extensions"
  $end = (Get-Date).AddSeconds(20)
  while ((Get-Date) -lt $end -and (LogCount "extensions listed count=") -le $before) { Start-Sleep -Milliseconds 200 }
  Start-Sleep -Seconds 1
}
function Add($path, $count) { $before = LogCount "extensions listed count="; Send-Key "ext $path"; return (Listed $count $before) }
function Unpacked() { return @(Get-ChildItem (Join-Path $script:profileDir "extensions") -Directory -ErrorAction SilentlyContinue).Count }

try {
  Start-App "extensions"
  WaitLog "perf filters_(compiled|cache_loaded)" 30 | Out-Null
  "--- before"
  Check "Inkr is blocking" (Probe $ours)
  OpenPage
  Check "the page opens with nothing added (the engine's own extensions are not listed)" ((ReadLog) -match "extensions listed count=0")
  Capture "ext-empty"

  "--- adding a folder"
  Check "it is added and listed" (Add $extension 1)
  Start-Sleep -Seconds 1
  Capture "ext-added"
  Check "its files were copied into the profile" ((Unpacked) -eq 1)
  Check "it blocks, and Inkr's blocking stands aside" (Probe $theirs)
  Restart-App "extensions"
  Check "it is still there after a restart" (Probe $theirs)

  "--- the buttons"
  OpenPage
  Capture "ext-page"
  $before = LogCount "extensions listed count="
  Click 832 415   # Turn off
  Check "Turn off" (Listed 1 $before)
  Check "switched off, Inkr blocks again" (Probe $ours)
  OpenPage
  $before = LogCount "extensions listed count="
  Click 832 415   # Turn on
  Check "Turn on" (Listed 1 $before)
  Start-Sleep -Seconds 1
  Capture "ext-on"
  Click 741 415   # Settings
  Check "Settings opens the extension's own page in a tab" (WaitTitle "^test blocker settings" 15)
  Send-Key "ctrl-w"
  Start-Sleep -Seconds 2
  OpenPage
  $before = LogCount "extensions listed count="
  Click 922 415   # Remove
  Check "Remove" (Listed 0 $before)
  Start-Sleep -Seconds 1
  Check "its copy is deleted" ((Unpacked) -eq 0)
  Check "Inkr blocks again" (Probe $ours)

  "--- adding a .zip, and something that is no extension"
  $zip = Join-Path $OutDir "test-extension.zip"
  Compress-Archive -Path (Join-Path $extension "*") -DestinationPath $zip -Force
  OpenPage
  Check "the archive is added" (Add $zip 1)
  Check "and blocks" (Probe $theirs)
  OpenPage
  $failures = LogCount "extension operation failed"
  Send-Key "ext $(Join-Path $PSScriptRoot 'fixtures\filters.txt')"
  Start-Sleep -Seconds 3
  Check "a file that is no archive is refused" ((LogCount "extension operation failed") -eq $failures + 1)
  Check "and leaves nothing behind" ((Unpacked) -eq 1)
  Capture "ext-refused"
  $before = LogCount "extensions listed count="
  OpenPage
  Click 922 415
  Check "removed again" (Listed 0 $before)

  if ($env:INKR_UBOL_ZIP) {
    "--- uBlock Origin Lite"
    Start-Sleep -Seconds 1
    Check "it is added" (Add $env:INKR_UBOL_ZIP 1)
    Check "it does the blocking" (WaitLog "an extension does the blocking on=true" 5)
    Start-Sleep -Seconds 10
    Send-Key "go $base/trackers"
    Check "it refuses requests to two trackers" (WaitTitle "^trackers criteo=blocked score=blocked control=loaded" 30)
    OpenPage
    Capture "ext-ubol"
    Click 741 415
    Check "its dashboard opens" (WaitTitle "^uBO Lite" 20)
    Start-Sleep -Seconds 2
    Capture "ext-ubol-dashboard"
  }

  Stop-App
} finally {
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing | Out-Null } catch {}
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  $env:INKR_FILTER_LISTS = $null
}
Finish
