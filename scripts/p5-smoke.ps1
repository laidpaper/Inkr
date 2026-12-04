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

  "--- 5.6 suggestions"
  function SuggestDump() {
    Dump | Out-Null
    return (ReadLog) -split "`n" | Where-Object { $_ -match "dump suggestions=" } | Select-Object -Last 1
  }
  Focus-Omnibox; TypeText "loc"
  Start-Sleep -Milliseconds 1500
  $s = SuggestDump
  Check "typing lists matches in a popup" (($s -match "open=true") -and ($s -match "localhost:8936"))
  Check "exactly one popup window is open" ((Find-Popups).Count -eq 1)
  if ((Find-Popups).Count -ge 1) { Capture "p5-suggestions" (Find-Popups)[0] }
  TypeText "alhost:8936/tw"
  Start-Sleep -Milliseconds 1500
  $s = SuggestDump
  Check "typing goes on in the address bar while the list is open, and narrows the list" ($s -match 'suggestions=\["http://localhost:8936/two"')
  # Issue #1: resizing the list for the narrower matches activated it, so the browser window
  # lost the keyboard. The script types with posted messages, which arrive either way: ask Windows.
  $pop = @(Find-Popups)
  Check "narrowing the list leaves the browser window active" (($pop.Count -eq 1) -and ([W]::ActiveOf($script:h) -ne $pop[0]))
  if ($pop.Count -eq 1) {
    $p0 = New-Object W+Rect; $w0 = New-Object W+Rect
    [W]::GetWindowRect($pop[0], [ref]$p0) | Out-Null; [W]::GetWindowRect($script:h, [ref]$w0) | Out-Null
    # SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE
    [W]::SetWindowPos($script:h, [IntPtr]::Zero, $w0.Left + 40, $w0.Top + 30, 0, 0, 0x15) | Out-Null
    Start-Sleep -Milliseconds 800
    $p1 = New-Object W+Rect
    [W]::GetWindowRect($pop[0], [ref]$p1) | Out-Null
    Check "the list follows the window when it moves" ((($p1.Left - $p0.Left) -eq 40) -and (($p1.Top - $p0.Top) -eq 30))
    [W]::SetWindowPos($script:h, [IntPtr]::Zero, $w0.Left, $w0.Top, 0, 0, 0x15) | Out-Null
    Start-Sleep -Milliseconds 800
  }
  Press 0x28 0x50   # Down
  $s = SuggestDump
  Check "Down selects the first row" ($s -match "selected=Some\(0\)")
  Enter
  Check "Enter opens the selected row" (WaitTitle "^two " 15)
  Start-Sleep -Milliseconds 500
  Check "and the list is gone" ((Find-Popups).Count -eq 0)

  Focus-Omnibox; TypeText "localhost:8936/o"
  Start-Sleep -Milliseconds 1500
  Check "a list again for the next text" ((Find-Popups).Count -eq 1)
  # The first match, under the row for the text as typed: 8 px reach into the address bar, the
  # 1 px line, 6 px padding, one 36 px row and its 4 px gap, half a row.
  if ((Find-Popups).Count -ge 1) { Click 100 73 (Find-Popups)[0] }
  Check "clicking a row opens it" (WaitTitle "^one " 15)
  Start-Sleep -Milliseconds 500
  Check "and the list is gone after the click" ((Find-Popups).Count -eq 0)

  Focus-Omnibox; TypeText "localhost:8936/o"
  Start-Sleep -Milliseconds 1500
  $historyBefore = DumpNumber "history"
  Press 0x28 0x50
  Send-Key "key shift-delete"
  Start-Sleep -Milliseconds 800
  Check "Shift+Delete forgets the selected page" ((DumpNumber "history") -eq ($historyBefore - 1))
  $s = SuggestDump
  Check "and with no match left only the row for the typed text stays" (($s -match 'suggestions=\[\]') -and ($s -match "open=true") -and ((Find-Popups).Count -eq 1))
  Escape
  Start-Sleep -Milliseconds 500

  Focus-Omnibox; TypeText "no such page anywhere"
  Start-Sleep -Milliseconds 1500
  $s = SuggestDump
  Check "text without matches still lists the row that searches for it" (($s -match 'suggestions=\[\]') -and ($s -match "open=true"))
  Escape
  Start-Sleep -Milliseconds 500

  Focus-Omnibox; TypeText "loc"
  Start-Sleep -Milliseconds 1500
  Escape
  Start-Sleep -Milliseconds 500
  Check "Escape closes the list" (((SuggestDump) -match "open=false") -and (Find-Popups).Count -eq 0)

  "--- 5.7 per-site zoom"
  $other = "http://127.0.0.1:$port"
  Focus-Omnibox; TypeText "$base/one"; Enter
  Check "a page on localhost loads at 100%" (WaitTitle "^one 1264x" 15)
  Send-Key "ctrl-="
  Check "Ctrl+= zooms it to 110%" (WaitTitle "^one 1149x" 8)
  Focus-Omnibox; TypeText "$other/two"; Enter
  Check "another site opens at 100%, not at the zoom of the one before" (WaitTitle "^two 1264x" 15)
  Send-Key "ctrl--"
  Check "and has a zoom of its own (90%)" (WaitTitle "^two 1404x" 8)
  Focus-Omnibox; TypeText "$base/find"; Enter
  Check "going back to the first site brings back its zoom" (WaitTitle "^find 1149x" 15)
  Start-Sleep -Seconds 1
  Restart-App "p5d"
  Focus-Omnibox; TypeText "$other/one"; Enter
  Check "the zoom of a site is still there after a restart" (WaitTitle "^one 1404x" 20)
  Capture "p5-site-zoom"
  Stop-App
} finally {
  if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force }
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing -TimeoutSec 3 | Out-Null } catch {}
  Start-Sleep -Milliseconds 300
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
}
Finish
