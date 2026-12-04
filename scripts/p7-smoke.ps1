# Smoke test for P7 (downloads, permissions, certificate warnings, sign-in, popups). Message-only
# like the other scripts, with local pages; downloads go to a folder of the run's own. Needs a debug
# build and no other Inkr running.
#
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 p7-smoke
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")

$port = 8941
$serverLog = Join-Path $OutDir "p7-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\p7-server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
Start-Sleep -Seconds 2
$dl = Join-Path $OutDir "p7-downloads-$PID"
Remove-Item $dl -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $dl | Out-Null
$env:INKR_DOWNLOAD_DIR = $dl
# A made-up camera (never a real one): the engine asks for permission all the same.
$env:INKR_BROWSER_ARGS = "--use-fake-device-for-media-stream"

# A server with a certificate nobody trusts, made for this run with Git's openssl.
$tlsPort = 8942
$tls = "https://localhost:$tlsPort"
# <git>\mingw64\libexec\git-core -> <git>\mingw64\bin\openssl.exe
$openssl = Join-Path (Split-Path (Split-Path (& git --exec-path))) "bin\openssl.exe"
$certs = Join-Path $OutDir "p7-cert-$PID"
New-Item -ItemType Directory -Force $certs | Out-Null
$ErrorActionPreference = "SilentlyContinue"
& $openssl req -x509 -newkey rsa:2048 -nodes -keyout "$certs\key.pem" -out "$certs\cert.pem" -days 1 -subj "/CN=localhost" 2>&1 | Out-Null
$ErrorActionPreference = "Continue"
$tlsServer = Start-Process $openssl -PassThru -WindowStyle Hidden -RedirectStandardOutput "$certs\server.log" -ArgumentList @(
  "s_server", "-quiet", "-accept", $tlsPort, "-cert", "`"$certs\cert.pem`"", "-key", "`"$certs\key.pem`"", "-www")

# The buttons of the certificate warning.
$CertBack = 550
$CertProceed = 685
$CertY = 532

Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Owners {
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint flags);
  public static IntPtr Root(IntPtr h) { return GetAncestor(h, 3); }   // GA_ROOTOWNER
}
"@
# Visible top-level windows of any process on this desktop.
function Desktop-Windows() {
  $all = New-Object System.Collections.Generic.List[IntPtr]
  [W]::EnumWindows({ param($h, $l) if ([W]::IsWindowVisible($h)) { $all.Add($h) }; return $true }, [IntPtr]::Zero) | Out-Null
  return $all
}
function Owned-Windows() { return @(Desktop-Windows | Where-Object { $_ -ne $script:h -and [Owners]::Root($_) -eq $script:h }) }
function File-Dialogs() { return @(Desktop-Windows | Where-Object { [W]::ClassOf($_) -eq "#32770" }) }
function WaitLogCount($pattern, $count, $seconds) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) { if ((LogCount $pattern) -ge $count) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}

function Size($name) { $f = Join-Path $dl $name; if (Test-Path $f) { return (Get-Item $f).Length } else { return -1 } }
# Bytes on disk in the download folder, finished or not.
function Bytes() { return [long](Get-ChildItem $dl -File -Force -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum }
function States($state) { return LogCount "download changed id=\d+ state=`"$state`"" }
function WaitState($state, $count, $seconds = 20) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) { if ((States $state) -ge $count) { return $true }; Start-Sleep -Milliseconds 200 }
  return $false
}
# The icon left of the address, and the buttons of the bar that asks (below the bookmarks bar).
$SiteIcon = 144
$AskY = 157
$AskAllow = 1058
$AskBlock = 1166
$AskClose = 1238
# The bar's buttons (1280x800 window): first slot, second slot, show in folder, all, close.
$BarY = 772
function Bar-First() { Click 848 $BarY }
function Bar-Second() { Click 936 $BarY }
function Bar-Reveal() { Click 1044 $BarY }
function Bar-All() { Click 1172 $BarY }
function Bar-Close() { Click 1254 $BarY }

try {
  Start-App "p7"

  "--- 7.1 downloads"
  Send-Key "go $base/page"
  Check "the page loads" (WaitTitle "^dl page" 20)
  Send-Key "go $base/file/big.bin?mb=12&ms=60"
  Check "the download starts without a question" (WaitLog "download started" 20)
  Start-Sleep -Seconds 2
  Capture "p7-download-running"
  Bar-First
  Check "Pause pauses it" (WaitState "paused" 1 10)
  Start-Sleep -Seconds 2
  $before = Bytes
  Start-Sleep -Seconds 3
  Check "no more bytes arrive while paused ($before of $(12MB))" ((Bytes) -eq $before -and $before -lt 12MB)
  Capture "p7-download-paused"
  Bar-First
  Check "Resume takes it up again" (WaitState "running" 1 10)
  Check "it completes" (WaitState "completed" 1 60)
  Check "the whole file is in the folder under its own name" ((Size "big.bin") -eq 12MB)
  Capture "p7-download-done"
  Bar-Reveal
  Check "Show in folder works" (WaitLog "would show in folder path=.*big\.bin" 5)
  Bar-Second
  Check "Open works" (WaitLog "would open path=.*big\.bin" 5)

  Send-Key "go $base/file/big.bin?mb=1&ms=0"
  Check "a second file of the same name is numbered" (WaitState "completed" 2 30)
  Check "and the first is untouched" ((Size "big (1).bin") -eq 1MB -and (Size "big.bin") -eq 12MB)

  "--- a download and its tab"
  Send-Key "ctrl-t"
  Send-Key "go $base/file/closing.bin?mb=6&ms=60"
  WaitLog "download started .*closing\.bin" 20 | Out-Null
  Start-Sleep -Seconds 1
  Send-Key "ctrl-w"
  Check "closing the tab does not stop its download" (WaitState "completed" 3 40)
  Check "the file is whole" ((Size "closing.bin") -eq 6MB)

  Send-Key "go $base/file/unwanted.bin?mb=20&ms=100"
  WaitLog "download started .*unwanted\.bin" 20 | Out-Null
  Start-Sleep -Seconds 1
  Bar-Second
  Check "Cancel cancels it" (WaitState "cancelled" 1 10)
  Start-Sleep -Seconds 2
  Check "and no file is left" ((Size "unwanted.bin") -eq -1)
  Bar-Close
  Start-Sleep -Milliseconds 500
  Capture "p7-bar-closed"

  "--- the page of downloads"
  Send-Key "ctrl-j"
  Check "Ctrl+J opens it" (WaitTitle "^Downloads" 5)
  Start-Sleep -Seconds 1
  Capture "p7-downloads-page"
  Send-Key "ctrl-w"
  Send-Key "go $base/file/cut.bin?mb=40&ms=100"
  WaitLog "download started .*cut\.bin" 20 | Out-Null
  Start-Sleep -Seconds 1
  Copy-Item $script:log "$($script:log).first" -Force
  Restart-App "p7"
  Send-Key "ctrl-j"
  Check "after a restart the list is still there" (WaitTitle "^Downloads" 5)
  Start-Sleep -Seconds 1
  Capture "p7-downloads-restart"
  Send-Key "dump"
  Check "with the unfinished one marked" (WaitLog "dump downloads=5 interrupted=1" 5)
  Send-Key "ctrl-w"

  "--- ask where to save"
  Click 1245 71
  $menu = (Find-Popups)[0]
  Capture "p7-menu" $menu
  # "Ask where to save downloads": above the last row (Settings) and its separator.
  $r = New-Object W+Rect
  [W]::GetWindowRect($menu, [ref]$r) | Out-Null
  Click 100 ($r.Bottom - $r.Top - 1 - 6 - 18 - 36 - 13) $menu
  Start-Sleep -Milliseconds 500
  Send-Key "go $base/file/asked.bin?mb=1&ms=0"
  $dialog = $null
  $end = (Get-Date).AddSeconds(15)
  while (-not $dialog -and (Get-Date) -lt $end) {
    Start-Sleep -Milliseconds 300
    $dialog = @([W]::TopLevel([uint32]$script:app.Id) | Where-Object { [W]::ClassOf($_) -eq "#32770" })[0]
  }
  Check "the system's save dialog opens" ($null -ne $dialog)
  if ($dialog) {
    Check "nothing is saved while it is open" ((Size "asked.bin") -eq -1)
    [W]::PostMessage($dialog, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
    Check "closing it drops the download" (WaitLog "download not wanted" 10)
  }
  "--- 7.2 permissions"
  Send-Key "go $base/perm?what=camera"
  Check "asking for the camera shows our bar" (WaitLog "permission asked.*kind=.?camera" 20)
  Start-Sleep -Seconds 1
  Check "and the page waits" ((Title) -match "^asking")
  Capture "p7-permission-bar"
  Click $AskBlock $AskY
  Check "Block refuses it" (WaitTitle "^camera NotAllowedError" 10)
  Capture "p7-permission-answered"
  Send-Key "go $base/perm?what=camera&again"
  Check "the saved answer is used without asking" ((WaitLog "permission answered as saved.*camera.*allow=false" 10) -and (WaitTitle "^camera NotAllowedError" 10))
  Send-Key "go $base/perm?what=notify"
  Check "notifications are asked about too" (WaitLog "permission asked.*notifications" 20)
  Start-Sleep -Seconds 1
  Click $AskAllow $AskY
  Check "Allow grants it" (WaitTitle "^notify granted" 10)
  Send-Key "go $base/perm?what=notify&host=other"
  Send-Key "go http://127.0.0.1:$port/perm?what=notify"
  Check "another site is asked for itself" (WaitLog "permission asked.*origin=.?http://127.0.0.1" 20)
  Start-Sleep -Seconds 1
  Click $AskClose $AskY
  Check "closing the bar refuses for now" (WaitTitle "^notify (denied|default)" 10)
  $asked = LogCount "permission asked.*origin=.?http://127.0.0.1"
  Send-Key "go http://127.0.0.1:$port/perm?what=notify&again"
  Start-Sleep -Seconds 3
  Check "and it asks again next time" ((LogCount "permission asked.*origin=.?http://127.0.0.1") -gt $asked)
  Send-Key "go $base/page"
  Check "leaving the page takes the question away" (WaitTitle "^dl page" 10)
  Restart-App "p7"
  Send-Key "go $base/perm?what=camera&restarted"
  Check "the choice persists across restarts" ((WaitTitle "^camera NotAllowedError" 20) -and (LogCount "permission asked") -eq 0)

  "--- 7.2 the site menu"
  Send-Key "go $base/store?set"
  Check "the page stores a cookie and local data" (WaitTitle "^store cookie=1 local=1" 20)
  Send-Key "go $base/store"
  Check "which a page without ?set finds again" (WaitTitle "^store cookie=1 local=1" 20)
  Start-Sleep -Seconds 1
  Click $SiteIcon 71
  $menu = (Find-Popups)[0]
  Check "the icon left of the address opens the site menu" ($null -ne $menu)
  Capture "p7-site-menu" $menu
  Click 100 74 $menu
  Check "a click on Camera: blocked forgets it" (WaitLog "site permission .*camera.*allowed=None" 5)
  Start-Sleep -Milliseconds 800
  $menu = @(Find-Popups)[0]
  Check "and the menu shows again" ($null -ne $menu)
  if ($menu) {
    $r = New-Object W+Rect
    [W]::GetWindowRect($menu, [ref]$r) | Out-Null
    Click 100 ($r.Bottom - $r.Top - 1 - 6 - 18) $menu
  }
  Check "Clear site data deletes it and reloads" ((WaitLog "site data cleared" 10) -and (WaitTitle "^store cookie=0 local=0" 15))

  Stop-App

  "--- 7.3 certificate errors"
  Start-App "p7"
  Send-Key "go $base/page"
  WaitTitle "^dl page" 20 | Out-Null
  Send-Key "go $tls/"
  Check "a certificate nobody trusts is reported" (WaitLog "certificate error .*url=$tls" 20)
  Start-Sleep -Seconds 2
  Check "the page is not shown: our warning is" ($null -eq (Find-PageWindow))
  Capture "p7-certificate"
  Click $CertBack $CertY
  Check "Go back returns to where the tab was" ((WaitLog "left a page with a certificate error" 5) -and (WaitTitle "^dl page" 10))
  Start-Sleep -Seconds 1
  Check "the tab has its address again" ((Dump) -match "tabs=\[`"$base/page`"\]")
  Capture "p7-certificate-back"
  Send-Key "go $tls/?again"
  Check "going there again warns again" (WaitLog "certificate error .*again" 20)
  Start-Sleep -Seconds 2
  Click $CertProceed $CertY
  Check "Proceed loads the page" ((WaitLog "going on despite" 5) -and (WaitTitle "localhost:$tlsPort" 20))
  Start-Sleep -Seconds 2
  Check "the page is shown" ($null -ne (Find-PageWindow))
  Capture "p7-certificate-proceeded"
  Stop-App

  "--- 7.3 an expired certificate on the real web (badssl.com)"
  $reachable = try { (New-Object Net.Sockets.TcpClient).ConnectAsync("expired.badssl.com", 443).Wait(8000) } catch { $false }
  if ($reachable) {
    Start-App "p7"
    Send-Key "go https://expired.badssl.com/"
    Check "badssl's expired certificate shows our warning" (WaitLog "certificate error .*expired.badssl.com" 30)
    Start-Sleep -Seconds 2
    Capture "p7-badssl"
    Stop-App
  } else { "        (skipped: expired.badssl.com does not answer)" }

  "--- 7.4 signing in (HTTP authentication)"
  Start-App "p7"
  Send-Key "go $base/page"
  WaitTitle "^dl page" 20 | Out-Null
  Send-Key "go $base/auth"
  Check "the question is ours" (WaitLog "sign-in asked" 20)
  Start-Sleep -Seconds 2
  Check "the page is not shown while it asks" ($null -eq (Find-PageWindow))
  Capture "p7-auth"
  Escape
  Check "Escape gives up" ((WaitLog "sign-in cancelled" 5) -and (WaitTitle "^auth denied" 10))
  Send-Key "go $base/auth?wrong"
  Start-Sleep -Seconds 3
  TypeText "tester"
  Enter
  Start-Sleep -Milliseconds 800
  TypeText "not-it"
  Enter
  Check "a wrong password asks again" ((WaitLog "signing in" 5) -and (WaitLogCount "sign-in asked" 3 10))
  Start-Sleep -Seconds 2
  TypeText "tester"
  Enter
  Start-Sleep -Milliseconds 800
  TypeText "fixture-pass-1"
  Capture "p7-auth-typed"
  Enter
  Check "the right one gets in" (WaitTitle "^auth ok" 10)
  Check "no password is in the log" (-not ((ReadLog) -match "fixture-pass|not-it"))

  "--- 7.4 script dialogs and the file picker stay WebView2's"
  Send-Key "go $base/alert"
  WaitTitle "^alerting" 10 | Out-Null
  Start-Sleep -Seconds 3
  Check "alert() stops the page until it is answered" ((Title) -match "^alerting")
  Capture "p7-alert"
  Escape-InPage
  foreach ($w in Owned-Windows) { Press 0x1B 0x01 $w }
  Check "and closing it lets the page go on" (WaitTitle "^alert closed" 10)
  Send-Key "go $base/upload"
  Check "the upload page loads" (WaitTitle "^upload" 10)
  Start-Sleep -Seconds 2
  Click 200 200 (Find-PageWindow)
  $dialog = $null
  $end = (Get-Date).AddSeconds(15)
  while (-not $dialog -and (Get-Date) -lt $end) {
    Start-Sleep -Milliseconds 300
    $dialog = @(File-Dialogs)[0]
  }
  Check "choosing a file opens the system's dialog" ($null -ne $dialog)
  if ($dialog) {
    Check "which belongs to the browser window" ([Owners]::Root($dialog) -eq $script:h)
    [W]::PostMessage($dialog, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
    Start-Sleep -Seconds 1
  }

  "--- 7.5 notifications"
  # A site nothing was answered for yet.
  Send-Key "go http://127.0.0.1:$port/shownote"
  Check "the page asks first" (WaitLog "permission asked.*notifications" 20)
  Start-Sleep -Seconds 1
  Click $AskAllow $AskY
  Check "once allowed, the notification reaches the engine" (WaitLog "notification received title=.?Inkr fixture" 10)
  Check "and the page hears it was shown" (WaitTitle "^note shown" 10)

  "--- 7.x popups"
  function TabCount() { if ((Dump) -match "dump tabs=\[([^\]]*)\]") { return ([regex]::Matches($Matches[1], '"[^"]*"')).Count } else { return -1 } }
  Send-Key "go $base/popups"
  Check "a window asked for by a script alone is held back" (WaitLog "popup blocked" 20)
  Start-Sleep -Seconds 1
  Check "no tab was opened" ((TabCount) -eq 1)
  Capture "p7-popup-bar"
  Click $AskAllow $AskY
  Check "Open opens it in a tab" ((WaitTitle "^dl page" 10) -and (TabCount) -eq 2)
  Send-Key "ctrl-w"
  Send-Key "go $base/popups?click"
  Check "the new page is blocked again" (WaitLogCount "popup blocked" 2 20)
  Start-Sleep -Seconds 1
  Click 400 400 (Find-PageWindow)
  Check "a click on a link opens its tab at once" ((WaitTitle "^dl page" 10) -and (TabCount) -eq 2)
  Send-Key "ctrl-w"
  Start-Sleep -Seconds 1
  Click $AskBlock $AskY
  Check "Always allow opens the held one" ((WaitLog "site permission .*popups.*allowed=Some\(true\)" 5) -and (WaitTitle "^dl page" 10))
  Send-Key "ctrl-w"
  $blocked = LogCount "popup blocked"
  Send-Key "go $base/popups?allowed"
  Check "and later ones open by themselves" ((WaitTitle "^dl page" 15) -and (LogCount "popup blocked") -eq $blocked)
  Stop-App
} finally {
  if ($tlsServer -and -not $tlsServer.HasExited) { Stop-Process -Id $tlsServer.Id -Force }
  Remove-Item $certs -Recurse -Force -ErrorAction SilentlyContinue
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing | Out-Null } catch {}
  Start-Sleep -Milliseconds 500
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  Remove-Item $dl -Recurse -Force -ErrorAction SilentlyContinue
  $env:INKR_DOWNLOAD_DIR = $null
  $env:INKR_BROWSER_ARGS = $null
}
Finish
