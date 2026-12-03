# The real scriptlets (ADR-009): the app downloads uBlock Origin's modules (the pinned release) and
# the lists, converts the modules, and a local page checks that real uBlock scriptlets take effect.
# Then two live sites are loaded to see that nothing falls apart. Uses the network and a throwaway
# profile; clicks nothing on the sites. Needs a debug build and no other Inkr running:
#
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 scriptlets-real
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")

$port = 8939
$serverLog = Join-Path $OutDir "scriptlets-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
Start-Sleep -Seconds 2

function Lines($pattern) {
  foreach ($line in ((ReadLog) -split "`n" | Where-Object { $_ -match $pattern })) {
    Write-Host "        $($line.Trim() -replace '^\S+\s+', '')"
  }
}
function Quit-App() {
  [W]::PostMessage($script:h, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
  $script:app.WaitForExit(30000) | Out-Null
  if (-not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  Start-Sleep -Seconds 3
}

try {
  "--- first start: download, compile, convert"
  $env:INKR_FILTER_LISTS = "default"
  Start-App "ubo-first"
  Check "the scriptlet modules arrive" (WaitLog "scriptlet modules downloaded" 120)
  Check "they are converted" (WaitLog "scriptlets converted count=\d+" 60)
  Check "and loaded into the matcher" (WaitLog "scriptlet resources loaded count=\d+" 30)
  Start-Sleep -Seconds 2
  Lines "filter list|scriptlet|perf filters_"
  $filters = Join-Path $script:profileDir "filters"
  Get-ChildItem $filters -File | ForEach-Object { Write-Host ("        {0}  {1:N0} bytes" -f $_.Name, $_.Length) }
  $modules = @(Get-ChildItem (Join-Path $filters "ubo") -Recurse -File -Filter *.js)
  Write-Host ("        modules: {0} files, {1:N0} bytes" -f $modules.Count, ($modules | Measure-Object Length -Sum).Sum)
  foreach ($list in "ublock-filters", "ublock-quick-fixes") {
    $text = Get-Content (Join-Path $filters "$list.txt")
    Write-Host ("        {0}: {1} scriptlet rules; includes: {2}" -f $list, @($text | Select-String '##\+js\(').Count,
      ((@($text | Select-String '^!#include ') | ForEach-Object { $_.Line.Substring(10) }) -join ", "))
  }
  $converted = (Get-ChildItem $filters -Filter "resources-*.json").FullName
  $kept = Join-Path $OutDir "ubo-resources.json"
  Copy-Item $converted $kept -Force

  "--- second start: nothing is fetched again"
  Quit-App
  Start-App "ubo-second"
  Check "the converted file is used" (WaitLog "scriptlet resources loaded count=\d+" 30)
  Start-Sleep -Seconds 5
  Check "nothing is downloaded or converted" (-not ((ReadLog) -match "downloaded|converting"))

  "--- a live news site with everything on"
  Send-Key "go https://www.dailymail.co.uk/home/index.html"
  Start-Sleep -Seconds 30
  Send-Key "dump"; Start-Sleep -Seconds 1
  Lines "dump shield="
  Write-Host "        title: $(Title)"
  Capture "ubo-news"
  Send-Key "go https://www.youtube.com/"
  Start-Sleep -Seconds 20
  Send-Key "dump"; Start-Sleep -Seconds 1
  @((ReadLog) -split "`n" | Where-Object { $_ -match "dump shield=" }) | Select-Object -Last 1 | ForEach-Object { Write-Host "        $($_ -replace '^.*dump ', '')" }
  Write-Host "        title: $(Title)"
  Capture "ubo-youtube"
  Quit-App

  "--- real uBlock scriptlets on a local page"
  $rules = Join-Path $OutDir "ubo-local-rules.txt"
  Set-Content -Path $rules -Encoding ascii -Value @(
    "localhost##+js(set-constant, inkrFlag, true)",
    "localhost##+js(aopr, inkrTrap)",
    "localhost##+js(json-prune, ads)",
    "localhost##+js(trusted-set-cookie, inkrTrusted, 1)")
  $env:INKR_FILTER_LISTS = $rules
  $env:INKR_SCRIPTLETS = $kept
  $script:profileDir = $null
  Start-App "ubo-local"
  Check "the real scriptlets are loaded" (WaitLog "scriptlet resources loaded count=\d+" 30)
  Send-Key "go $base/ubo"
  Check "set-constant, abort-on-property-read and json-prune work; a trusted one is refused" (WaitTitle "^ubo const=true trap=aborted pruned=true cookie=false" 20)
  Stop-App
} finally {
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing | Out-Null } catch {}
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  $env:INKR_FILTER_LISTS = $null
  $env:INKR_SCRIPTLETS = $null
}
Finish
