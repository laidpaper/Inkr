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
  $bar = 36   # the bookmarks bar above the page moves everything down
  Click 400 (217 + $bar)
  TypeText "two"
  Check "searching narrows the list to what matches (1 row)" (WaitLog 'history page loaded query=two rows=1' 8)
  Capture "p5-history-search"
  Click 957 (359 + $bar)   # the delete button of the first row
  Start-Sleep -Milliseconds 800
  Check "deleting an entry removes it from the database" ((DumpNumber "history") -eq 2)
  Click 604 (268 + $bar)   # Clear all history
  Start-Sleep -Milliseconds 800
  Check "Clear all history empties it" ((DumpNumber "history") -eq 0)
  Capture "p5-history-empty"


  "--- 5.4 bookmarks"
  Send-Key "ctrl-w"
  Check "back on the page" (WaitTitle "^find " 5)
  Check "the bookmarks bar is shown from the start: the page is 36px shorter" (WaitTitle "^find 1264x659" 5)
  Send-Key "ctrl-d"
  Start-Sleep -Milliseconds 800
  Check "it is in the database" ((DumpNumber "bookmarks") -eq 1)
  Capture "p5-bookmarked"
  Send-Key "ctrl-d"
  Start-Sleep -Milliseconds 800
  Check "Ctrl+D again removes it" ((DumpNumber "bookmarks") -eq 0)
  Send-Key "ctrl-d"
  Focus-Omnibox; TypeText "$base/two"; Enter; WaitTitle "^two " 15 | Out-Null
  Send-Key "ctrl-d"
  Start-Sleep -Milliseconds 800
  Check "two pages are bookmarked" ((DumpNumber "bookmarks") -eq 2)
  Send-Key "ctrl-shift-b"
  Check "Ctrl+Shift+B hides the bar: the page gets its height back" (WaitTitle "^two 1264x695" 5)
  Send-Key "ctrl-shift-b"
  Check "and shows it again" (WaitTitle "^two 1264x659" 5)
  Send-Key "ctrl-shift-o"
  Check "Ctrl+Shift+O opens the manager" (WaitTitle "^Bookmarks" 5)
  Start-Sleep -Seconds 1
  Capture "p5-bookmarks-manager"
  # The manager: rows are 40 px, the first at y=302 in the picture (client y=302), "New folder" at y=250.
  Click 344 250
  Start-Sleep -Milliseconds 800
  Check "New folder adds a folder at the end" ((DumpNumber "bookmarks") -eq 3)
  Click 923 382   # the pencil of the third row
  TypeText "Reading"; Enter
  Start-Sleep -Milliseconds 800
  Check "renaming a folder replaces the name" ((Dump) -match '"Reading/0"')
  DragVertical 400 342 382   # the second bookmark onto the folder
  Start-Sleep -Milliseconds 800
  $marks = Dump
  Check "dropping a bookmark on a folder puts it inside (parent is not the top level)" ($marks -match 'two [^"]*/[1-9]')
  Capture "p5-bookmarks-folder"
  Click 957 302   # delete the first row
  Start-Sleep -Milliseconds 800
  Check "deleting removes it" ((DumpNumber "bookmarks") -eq 2)

  "--- bookmarks survive a restart"
  Restart-App "p5b"
  Check "the bookmarks are still there after a restart" ((DumpNumber "bookmarks") -eq 2)
  Focus-Omnibox; TypeText "$base/find"; Enter
  Check "the bar is still shown after a restart: the page is 36px shorter" (WaitTitle "^find 1264x659" 15)
  Click 60 114   # the folder "Reading" in the bar
  Check "a folder in the bar opens a menu of what is in it" ((Find-Popups).Count -eq 1)
  if ((Find-Popups).Count -eq 1) { Capture "p5-bar-folder" (Find-Popups)[0] }
  Click-MenuRow 0
  Check "choosing a bookmark from it opens the page" (WaitTitle "^two " 15)

  "--- 5.5 session restore"
  Send-Key "ctrl-t"; TypeText "$base/one"; Enter; WaitTitle "^one " 15 | Out-Null
  Send-Key "ctrl-t"; TypeText "$base/find"; Enter; WaitTitle "^find " 15 | Out-Null
  RightClick 124 26; Click-MenuRow 2   # pin the first tab
  Send-Key "ctrl-3"   # the earlier sections left a second tab on the "two" page: tabs are two (pinned), two, one, find
  Check "the third tab is in front" (WaitTitle "^one " 5)
  Start-Sleep -Seconds 3   # the session is written 2 s after the last change
  Check "the session is in the database" ((Dump) -match 'session_bytes=[1-9]')
  $before = ((Dump) -split "`n" | Where-Object { $_ -match "dump tabs=" } | Select-Object -Last 1) -replace "^.*dump tabs=", ""
  Check "the session has four tabs, the first one pinned" ($before -match '^\[.*two\*.*one.*find.*\] active=Some\(\d+\)')
  Restart-App "p5c"
  $after = ((Dump) -split "`n" | Where-Object { $_ -match "dump tabs=" } | Select-Object -Last 1) -replace "^.*dump tabs=", ""
  Check "the same tabs come back, in the same order, the same one in front" ($after -eq $before)
  Check "the front tab loads" (WaitTitle "^one " 15)
  Check "and only that one has a page: one page was created" ((LogCount "page ready") -eq 1)
  Send-Key "ctrl-4"   # the last tab, which has no page yet
  Check "a tab that was not loaded loads when it is clicked" (WaitTitle "^find " 15)
  Check "and now there are two pages" ((LogCount "page ready") -eq 2)
  Capture "p5-restored"
  Stop-App
} finally {
  if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force }
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing -TimeoutSec 3 | Out-Null } catch {}
  Start-Sleep -Milliseconds 300
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
}
Finish
