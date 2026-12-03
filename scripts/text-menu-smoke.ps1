# The right-click menu of the address bar and the find bar: a window of its own, so the page cannot
# cover it. Only "Select all" is chosen: Cut, Copy and Paste would use your clipboard. Needs a
# debug build.
#
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 text-menu-smoke
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")

# The fourth row, below the separator.
function Choose-SelectAll() { Click 100 (1 + 6 + 36 * 3 + 13 + 18) (Find-Popups)[0] }
function Activate() {
  [W]::PostMessage($script:h, 0x6, [IntPtr]1, [IntPtr]::Zero) | Out-Null
  [W]::PostMessage($script:h, 0x7, [IntPtr]::Zero, [IntPtr]::Zero) | Out-Null
  Start-Sleep -Milliseconds 1500
}

try {
  Start-App "textmenu"
  "--- the address bar"
  Focus-Omnibox; TypeText "abc"
  Escape; Start-Sleep -Milliseconds 300
  Focus-Omnibox; TypeText "hello"
  RightClick 400 70
  Check "a right click opens one menu, in a window of its own" ((Find-Popups).Count -eq 1)
  Capture "textmenu-omnibox" (Find-Popups)[0]
  Capture "textmenu-window"
  Choose-SelectAll
  Check "choosing closes it" ((Find-Popups).Count -eq 0)
  Activate
  TypeText "zzz"; Enter
  Check "Select all selected the text: typing replaced it" (WaitLog 'event=Submit\("zzz"\)' 5)

  "--- the find bar"
  Start-Sleep -Seconds 3
  Send-Key "go about:blank"
  Start-Sleep -Seconds 2
  Send-Key "ctrl-f"
  Start-Sleep -Seconds 1
  Activate
  TypeText "needle"
  Start-Sleep -Milliseconds 500
  RightClick 900 154
  Check "it has the same menu" ((Find-Popups).Count -eq 1)
  Capture "textmenu-find" (Find-Popups)[0]
  Choose-SelectAll
  Activate
  TypeText "x"
  Capture "textmenu-find-after"   # the field should read just x
  Stop-App
} finally {
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
}
Finish
