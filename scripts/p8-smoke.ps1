# Smoke test for P8 (settings, command line, single instance, crash and log files), with pages from
# the local fixture server. Needs a debug build; nothing is opened outside the app.
#
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 p8-smoke
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")
$script:theme = ""   # the settings decide

$port = 8943
$serverLog = Join-Path $OutDir "p8-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
Start-Sleep -Seconds 2

function OpenSettings() { Send-Key "ctrl-,"; WaitTitle "^Settings" 5 | Out-Null; Start-Sleep -Seconds 1 }
function Saved($pattern) { return (WaitLog "settings changed settings=\{.*$pattern" 5) }

try {
  Start-App "p8"
  "--- 8.1 settings"
  Send-Key "ctrl-,"
  Check "Ctrl+, opens the settings" (WaitTitle "^Settings" 5)
  Start-Sleep -Seconds 1
  Capture "p8-settings"
  Click 730 536
  Check "Dark is saved" (Saved '"theme":"dark"')
  Start-Sleep -Seconds 1
  Capture "p8-settings-dark"
  Click 675 390
  Check "the search engine is saved" (Saved '"search_engine":"google"')
  Click 690 344
  Start-Sleep -Seconds 1
  TypeText "localhost:$port/one"; Enter
  Check "the homepage is saved as an address" (Saved "`"homepage`":`"http://localhost:$port/one`"")
  Click 820 298
  Check "starting on the homepage is saved" (Saved '"startup":"homepage"')
  Send-Key "alt-home"
  Check "Alt+Home goes to the homepage" (WaitTitle "^one " 15)

  OpenSettings
  [W]::SetWindowPos($script:h, [IntPtr]::Zero, 5200, 0, 1280, 1400, 0x0014) | Out-Null
  Start-Sleep -Seconds 2
  Capture "p8-settings-tall"
  Stop-App

  "--- after a restart"
  Start-App "p8-again"
  Check "it starts on the homepage" (WaitTitle "^one " 20)
  Capture "p8-restarted"
  Stop-App
} finally {
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing | Out-Null } catch {}
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
}
Finish
