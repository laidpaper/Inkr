# Smoke test for multiple windows (P3 task 3.9): no cross-talk between windows, closing one leaves
# the others working, closing the last quits. Message-only, like p3-smoke.ps1; needs a debug build
# and no other V-Browser running.
#
#   powershell -ExecutionPolicy Bypass -File scripts\windows-smoke.ps1
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")

$port = 8932
$serverLog = Join-Path $OutDir "windows-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"

function TitleOf($window) { return [W]::TitleOf($window) }
function WaitTitleOf($window, $pattern, $seconds) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) { if ((TitleOf $window) -match $pattern) { return $true }; Start-Sleep -Milliseconds 200 }
  Write-Host "        (waiting for '$pattern', the title is '$(TitleOf $window)')"
  return $false
}
# Ctrl+N in the newest window; returns the window that appears, parked off-screen.
function Open-Window() {
  $before = @(Find-Popups) + @($script:h)
  Send-Key "ctrl-n"
  $end = (Get-Date).AddSeconds(10)
  do { Start-Sleep -Milliseconds 100; $new = @(Find-Popups | Where-Object { $before -notcontains $_ }) } while (-not $new -and (Get-Date) -lt $end)
  if (-not $new) { return $null }
  [W]::SetWindowPos($new[0], [IntPtr]::Zero, 5200, 1000, 1280, 800, 0x0014) | Out-Null
  Start-Sleep -Seconds 3
  return $new[0]
}
function Navigate($window, $url) { TypeText $url $window; Press 0x0D 0x1C $window }

try {
  Start-App "windows"
  $first = $h

  "--- two windows"
  Focus-Omnibox; TypeText "$base/one"; Enter
  Check "window 1 loads page one" (WaitTitleOf $first "^one " 25)
  $second = Open-Window
  Check "Ctrl+N opens another window" ($null -ne $second)
  Check "it starts with a new tab" (WaitTitleOf $second "^New tab" 5)
  Navigate $second "$base/two"
  Check "typing in it navigates it: its address bar has the keyboard" (WaitTitleOf $second "^two " 15)
  Check "window 1 is untouched" ((TitleOf $first) -match "^one ")

  Send-Key "ctrl-="
  Check "zooming window 2" (WaitTitleOf $second "^two 1149x" 8)
  Check "leaves window 1 at 100%" ((TitleOf $first) -match "^one 1264x")

  Send-Key "1:ctrl-t"
  Check "a new tab in window 1" (WaitTitleOf $first "^New tab" 5)
  Check "leaves window 2 alone" ((TitleOf $second) -match "^two ")
  Send-Key "1:ctrl-w"
  Check "closing it returns window 1 to its page" (WaitTitleOf $first "^one " 5)
  Send-Key "ctrl-t"; Send-Key "ctrl-1"
  Check "tabs of window 2 are its own" (WaitTitleOf $second "^two " 5)

  "--- closing"
  [W]::PostMessage($first, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
  Start-Sleep -Seconds 3
  Check "closing window 1 keeps the app running" (-not $app.HasExited)
  $h = $second
  Focus-Omnibox; TypeText "$base/find"; Enter
  Check "window 2 still browses" (WaitTitleOf $second "^find " 15)
  $third = Open-Window
  Check "and can open another window" ($null -ne $third)
  Navigate $third "$base/one"
  Check "which works" (WaitTitleOf $third "^one " 15)
  [W]::PostMessage($third, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
  Start-Sleep -Seconds 2
  Check "closing the newest keeps window 2" ((-not $app.HasExited) -and ((TitleOf $second) -match "^find "))

  # Closes window 2, the last one.
  Stop-App
} finally {
  if ($app -and -not $app.HasExited) { Stop-Process -Id $app.Id -Force }
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing -TimeoutSec 3 | Out-Null } catch {}
  Start-Sleep -Milliseconds 300
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
}
Finish
