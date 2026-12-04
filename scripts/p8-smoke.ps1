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
$exe = Join-Path $Repo "target\debug\inkr.exe"
# Another start of the same profile, as another program would make it. Returns the process.
function Start-Second($arguments) {
  $env:INKR_PROFILE_DIR = $script:profileDir
  $out = Join-Path $OutDir "p8-second-$(Get-Random).log"
  if ($arguments) { $p = Start-Process $exe -ArgumentList $arguments -PassThru -RedirectStandardOutput $out }
  else { $p = Start-Process $exe -PassThru -RedirectStandardOutput $out }
  $env:INKR_PROFILE_DIR = $null
  return $p
}
function Windows-Of($process) {
  return @([W]::TopLevel([uint32]$process.Id) | Where-Object { [W]::ClassOf($_) -eq "Zed::Window" }).Count
}
function Saved($pattern) { return (WaitLog "settings changed settings=\{.*$pattern" 5) }

try {
  Start-App "p8"
  "--- 8.1 settings"
  # Issue #4: a profile without the setting decides it from the graphics card and keeps it.
  Check "the first start decides graphics acceleration and saves it" (Saved '"graphics_acceleration":(true|false)')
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

  "--- 8.3 one running browser"
  $second = Start-Second @("$base/two")
  Check "a second start ends by itself" ($second.WaitForExit(15000))
  Check "its address opens in the running browser" (WaitTitle "^two " 15)
  Check "as a new tab" ((Dump) -match "/one.*/two")
  $file = Join-Path $OutDir "from outside.html"
  Set-Content -Path $file -Value "<title>a local file</title><p>hello" -Encoding ascii
  $second = Start-Second @("`"$file`"")
  Check "a file path opens as a file" (WaitTitle "^a local file" 15)
  $before = Dump
  $second = Start-Second @("javascript:alert(1)")
  $second.WaitForExit(15000) | Out-Null
  Start-Sleep -Seconds 2
  Check "a script address is ignored (it only asks for a window)" (-not ((Dump) -match "javascript:"))
  Check "a start with nothing to open gives another window" ((Windows-Of $script:app) -eq 2)
  Stop-Process -Id $script:app.Id -Force
  Start-Sleep -Seconds 4

  "--- 8.4 addresses on the command line"
  $script:appArgs = @("$base/two?cmd")
  Start-App "p8-cmd"
  $script:appArgs = $null
  Check "the first start opens it" (WaitTitle "^two " 20)
  Stop-App
  Start-Sleep -Seconds 3

  "--- 8.6 what a crash leaves behind"
  Start-App "p8-crash"
  Send-Key "panic"
  Check "the process ends" ($script:app.WaitForExit(20000))
  $reports = @(Get-ChildItem (Join-Path $script:profileDir "crashes") -Filter "crash-*.txt" -ErrorAction SilentlyContinue)
  Check "a report is written" ($reports.Count -eq 1)
  Check "it says what happened" ($reports.Count -eq 1 -and (Get-Content $reports[0].FullName -Raw) -match "deliberate panic")
  if (-not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  Start-Sleep -Seconds 3

  "--- 8.3 without a runtime"
  $env:INKR_RUNTIME = "missing"
  $env:INKR_PROFILE_DIR = $script:profileDir
  $out = Join-Path $OutDir "p8-noruntime.log"
  $none = Start-Process $exe -PassThru -RedirectStandardOutput $out
  $env:INKR_RUNTIME = $null
  $env:INKR_PROFILE_DIR = $null
  $window = Wait-MainWindow $none
  Start-Sleep -Seconds 2
  Check "a notice is shown instead of the browser" ([W]::TitleOf($window) -eq "Inkr needs WebView2")
  Capture "p8-noruntime" $window
  [W]::PostMessage($window, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
  Check "closing it ends the program" ($none.WaitForExit(15000))
  if (-not $none.HasExited) { Stop-Process -Id $none.Id -Force }
} finally {
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing | Out-Null } catch {}
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
}
Finish
