# Smoke test for P3 (navigation and interaction). Message-only: posts to this app's own windows,
# never moves the cursor, never uses SendInput, and parks the window off-screen. Shortcuts that need
# modifiers go through the debug build's test hook (crates/app/src/test_hook.rs). Pages come from a
# local server (scripts/fixtures/server.ps1), so no network is needed.
#
#   powershell -ExecutionPolicy Bypass -File scripts\p3-smoke.ps1
#
# Needs a debug build and no other V-Browser running.
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")

$port = 8931
$serverLog = Join-Path $OutDir "p3-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
function Requests($path) { return @(Get-Content $serverLog | Where-Object { $_ -match "^GET $path " }) }

try {
  Start-App "p3"

  "--- 3.2 navigation"
  Focus-Omnibox; TypeText "$base/one"; Enter
  Check "page one loads" (WaitTitle "^one \d" 25)
  Focus-Omnibox; TypeText "$base/two"; Enter
  Check "page two loads" (WaitTitle "^two \d" 10)
  Send-Key "alt-left"
  Check "Alt+Left goes back" (WaitTitle "^one \d" 10)
  Send-Key "alt-right"
  Check "Alt+Right goes forward" (WaitTitle "^two \d" 10)
  $n = (Requests "/two").Count
  Send-Key "f5"; Start-Sleep -Seconds 2
  $after = Requests "/two"
  Check "F5 asks the server again" ($after.Count -gt $n)
  Check "F5 does not bypass the cache" ($after[-1] -notmatch "no-cache")
  $n = $after.Count
  Send-Key "ctrl-f5"; Start-Sleep -Seconds 2
  $after = Requests "/two"
  Check "Ctrl+F5 asks the server again" ($after.Count -gt $n)
  Check "Ctrl+F5 bypasses the cache (no-cache request)" ($after[-1] -match "no-cache")

  # The mouse's back button, posted to the page's own input window.
  $render = Find-PageWindow
  if ($render) {
    [W]::PostMessage($render, 0x20B, [IntPtr]0x00010020, (Pack 200 200)) | Out-Null; Start-Sleep -Milliseconds 80
    [W]::PostMessage($render, 0x20C, [IntPtr]0x00010000, (Pack 200 200)) | Out-Null
    Check "mouse back button over the page goes back (WebView2 native)" (WaitTitle "^one \d" 8)
  } else {
    Check "found the page's input window" $false
  }

  Stop-App
} finally {
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing -TimeoutSec 3 | Out-Null } catch {}
  Start-Sleep -Milliseconds 300
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
}
Finish
