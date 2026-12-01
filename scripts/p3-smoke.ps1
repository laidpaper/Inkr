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
  $n = @(Requests "/two").Count
  Send-Key "f5"; Start-Sleep -Seconds 2
  $after = @(Requests "/two")
  Check "F5 asks the server again" ($after.Count -gt $n)
  Check "F5 does not bypass the cache" ($after[-1] -notmatch "no-cache")
  $n = $after.Count
  Send-Key "ctrl-f5"; Start-Sleep -Seconds 2
  $after = @(Requests "/two")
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

  "--- 3.3 zoom"
  Focus-Omnibox; TypeText "$base/two"; Enter
  Check "page two loads at 100% (1264 CSS px wide)" (WaitTitle "^two 1264x" 10)
  Send-Key "ctrl-="
  Check "Ctrl+= zooms to 110% (narrower page)" (WaitTitle "^two 1149x" 8)
  Send-Key "ctrl-="
  Check "again: 125%" (WaitTitle "^two 1011x" 8)
  Send-Key "ctrl--"
  Check "Ctrl+- steps back to 110%" (WaitTitle "^two 1149x" 8)
  Focus-Omnibox; TypeText "$base/one"; Enter
  Check "the zoom stays after navigating" (WaitTitle "^one 1149x" 10)
  Click 1182 70   # the zoom badge at the right end of the address bar
  Check "clicking the badge resets to 100%" (WaitTitle "^one 1264x" 8)

  # Ctrl+wheel inside the page: the engine reports the change, the app adopts it.
  $render = Find-PageWindow
  $before = LogCount "zoom changed"
  [W]::PostMessage($render, 0x20A, [IntPtr]((120 -shl 16) -bor 0x0008), (Pack 5800 500)) | Out-Null
  $zoomed = WaitTitle "^one 1149x" 8
  Check "Ctrl+wheel in the page zooms it" $zoomed
  if ($zoomed) {
    Check "the app hears about it" ((LogCount "zoom changed") -gt $before)
    Focus-Omnibox; TypeText "$base/two"; Enter
    Check "a wheel zoom also stays after navigating" (WaitTitle "^two 1149x" 10)
  }
  Send-Key "ctrl-0"
  Check "Ctrl+0 resets to 100%" (WaitTitle " 1264x" 8)

  "--- 3.4 find in page"
  Focus-Omnibox; TypeText "$base/find"; Enter
  Check "the haystack page loads" (WaitTitle "^find 1264x695" 10)
  Send-Key "ctrl-f"
  Check "Ctrl+F opens a bar that pushes the page down by 44px" (WaitTitle "^find 1264x651" 8)
  TypeText "needle"
  Check "typing searches: 7 matches, the first highlighted" (WaitLog "find result tab=TabId\(0\) active=1 total=7" 8)
  Enter
  Check "Enter goes to the next match" (WaitLog "find result tab=TabId\(0\) active=2 total=7" 5)
  $n = LogCount "active=1 total=7"
  Click 1174 118   # the previous-match button
  Start-Sleep -Milliseconds 500
  Check "the up button goes back one" ((LogCount "active=1 total=7") -gt $n)
  TypeText "zzz"
  Check "text that is not there: 0 matches" (WaitLog "total=0" 8)
  Escape
  Check "Escape closes the bar and the page gets its height back" (WaitTitle "^find 1264x695" 8)
  Send-Key "ctrl-f"
  Check "the bar opens again" (WaitTitle "^find 1264x651" 8)
  Click 1238 118   # the close button
  Check "the close button closes it" (WaitTitle "^find 1264x695" 8)
  Send-Key "ctrl-f"; WaitTitle "^find 1264x651" 8 | Out-Null
  Focus-Omnibox; TypeText "$base/two"; Enter
  Check "navigating away closes the bar" (WaitTitle "^two 1264x695" 10)

  "--- 3.5 print and view source"
  # (DevTools opens its own visible window, so it is left to be checked by hand.)
  Focus-Omnibox; TypeText "$base/one"; Enter
  WaitTitle "^one 1264x695" 10 | Out-Null
  Send-Key "ctrl-u"
  Check "Ctrl+U opens the source in a new tab" (WaitTitle "^view-source:" 10)
  Start-Sleep -Seconds 2
  Capture "p3-view-source"
  Send-Key "ctrl-w"
  Check "closing it returns to the page" (WaitTitle "^one 1264x695" 8)
  Send-Key "ctrl-p"
  Start-Sleep -Seconds 4
  Capture "p3-print"
  Check "Ctrl+P is accepted" (-not ((ReadLog) -match "page command failed"))
  # A second tab is unaffected by the print preview in the first.
  Send-Key "ctrl-t"; Start-Sleep -Seconds 1
  Send-Key "ctrl-w"; Start-Sleep -Seconds 1

  "--- 3.6 fullscreen (the window itself is left where it is in a driven run)"
  Focus-Omnibox; TypeText "$base/video"; Enter
  Check "the video page loads" (WaitTitle "^video 1264x695" 10)
  Send-Key "f11"
  Check "F11 hides the tab strip and toolbar: the page gets the whole window" (WaitTitle "^video 1264x791" 8)
  Capture "p3-fullscreen"
  Send-Key "f11"
  Check "F11 again brings them back" (WaitTitle "^video 1264x695" 8)
  Send-Key "f11"; WaitTitle "^video 1264x791" 8 | Out-Null
  Escape-InPage
  Check "Escape in the page leaves F11 fullscreen" (WaitTitle "^video 1264x695" 8)

  Click 300 300 (Find-PageWindow)
  Check "a page asking for element fullscreen gets the whole window" (WaitTitle "^video 1264x791" 8)
  Escape-InPage
  Check "Escape leaves it" (WaitTitle "^video 1264x695" 8)
  Click 300 300 (Find-PageWindow)
  WaitTitle "^video 1264x791" 8 | Out-Null
  Send-Key "f11"
  Check "F11 leaves element fullscreen too" (WaitTitle "^video 1264x695" 8)
  Click 300 300 (Find-PageWindow)
  Check "and the page can ask again" (WaitTitle "^video 1264x791" 8)
  Send-Key "ctrl-t"; Start-Sleep -Seconds 1
  Send-Key "ctrl-w"
  Check "a new tab ends fullscreen, and the video page is back in its normal size" (WaitTitle "^video 1264x695" 8)
  Send-Key "f11"; WaitTitle "^video 1264x791" 8 | Out-Null
  Focus-Omnibox
  Check "Ctrl+L brings the address bar back" (WaitTitle "^video 1264x695" 8)

  Stop-App
} finally {
  if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force }
  try{ Invoke-WebRequest "$base/quit" -UseBasicParsing -TimeoutSec 3 | Out-Null } catch {}
  Start-Sleep -Milliseconds 300
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
}
Finish
