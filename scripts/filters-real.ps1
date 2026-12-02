# The P6 checks that need the real world: EasyList and EasyPrivacy downloaded from easylist.to by
# the app itself, how long the cached engine takes to load, blocking on an ad-heavy news site, and
# what the site's load time is with and without it. Uses the network and a throwaway profile; it
# clicks nothing on the site (no consent banner is accepted). Needs a release build with the test
# hook and no other Inkr running:
#
#   cargo build --release --features app/test-hook
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 filters-real
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")
$exe = Join-Path $Repo "target\release\inkr.exe"
$site = if ($env:INKR_REAL_SITE) { $env:INKR_REAL_SITE } else { "https://www.dailymail.co.uk/home/index.html" }
$siteLoads = 5

function Perf-Lines() {
  foreach ($line in ((ReadLog) -split "`n" | Where-Object { $_ -match "perf filters_|filter list" })) {
    Write-Host "        $($line.Trim() -replace '^\S+\s+', '')"
  }
}
function ShieldState() {
  Send-Key "dump"
  Start-Sleep -Milliseconds 700
  return @((ReadLog) -split "`n" | Where-Object { $_ -match "dump shield=" }) | Select-Object -Last 1
}
function Blocked() { if ((ShieldState) -match "blocked: (\d+)") { return [int]$Matches[1] } else { return -1 } }
# Navigates and waits for the load to finish (or 60 s), then a little longer for what comes late.
function Visit($url, $settle) {
  $before = LogCount "perf (first_)?page_load"
  Send-Key "go $url"
  $end = (Get-Date).AddSeconds(60)
  while ((LogCount "perf (first_)?page_load") -le $before -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 300 }
  Start-Sleep -Seconds $settle
}
function Load-Times() {
  return @([regex]::Matches((ReadLog), "perf (?:first_)?page_load ms=([\d.]+)") | ForEach-Object { [double]$_.Groups[1].Value })
}
function Quit-App() {
  [W]::PostMessage($script:h, 0x10, [IntPtr]0, [IntPtr]0) | Out-Null
  $script:app.WaitForExit(30000) | Out-Null
  if (-not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  Start-Sleep -Seconds 3
}

try {
  "--- first start: the lists are downloaded and compiled"
  $env:INKR_FILTER_LISTS = "default"
  Start-App "real-first" $exe
  Check "they are compiled" (WaitLog "perf filters_compiled ms=[\d.]+ lists=2" 120)
  Start-Sleep -Seconds 2
  Perf-Lines
  $filters = Join-Path $script:profileDir "filters"
  Get-ChildItem $filters | ForEach-Object { Write-Host ("        {0}  {1:N0} bytes" -f $_.Name, $_.Length) }
  # Kept for filter-perf (INKR_PERF_LISTS).
  Copy-Item (Join-Path $filters "*.txt") $OutDir -Force
  Quit-App

  "--- later starts: the cached engine"
  $cache = @()
  foreach ($i in 1..5) {
    Start-App "real-cache$i" $exe
    WaitLog "perf filters_cache_loaded" 30 | Out-Null
    if ((ReadLog) -match "perf filters_cache_loaded ms=([\d.]+)") { $cache += [double]$Matches[1] }
    Check "start $i downloads nothing" (-not ((ReadLog) -match "filter list downloaded"))
    if ($i -lt 5) { Quit-App }
  }
  Write-Host "        cache load ms: $($cache -join ', ')"
  Check "the cache loads in under 50 ms every time" ($cache.Count -eq 5 -and ($cache | Measure-Object -Maximum).Maximum -lt 50)

  "--- an ad-heavy news site: $site"
  Visit $site 20
  $blocked = Blocked
  Write-Host "        title: $(Title)"
  Write-Host "        blocked on this page: $blocked"
  Check "the shield counts refused requests" ($blocked -gt 0)
  Capture "real-blocked"
  Click 1155 71   # the shield
  Capture "real-shield-menu" (Find-Popups)[0]
  Click 100 74 (Find-Popups)[0]
  Start-Sleep -Seconds 30
  Check "switched off, nothing is refused" ((ShieldState) -match "on: false, blocked: 0")
  Capture "real-allowed"
  Quit-App

  "--- load time of that site, $siteLoads loads each way"
  $medians = @{}
  # Without, with, without again: a live site drifts.
  foreach ($mode in "off", "on", "off-again") {
    $script:profileDir = $null
    if ($mode -eq "on") { $env:INKR_NO_FILTER = $null; $env:INKR_FILTER_LISTS = (Join-Path $OutDir "easylist.txt") + ";" + (Join-Path $OutDir "easyprivacy.txt") }
    else { $env:INKR_NO_FILTER = "1"; $env:INKR_FILTER_LISTS = $null }
    Start-App "real-time-$mode" $exe
    if ($mode -eq "on") { WaitLog "perf filters_compiled" 60 | Out-Null }
    # One visit to warm up (redirects, a cold cache) that is not counted. The blank page in between
    # only leaves the site; its load is not timed.
    foreach ($i in 0..$siteLoads) { Visit $site 3; Send-Key "go about:blank"; Start-Sleep -Seconds 2 }
    $times = @(Load-Times | Select-Object -Skip 1 | Sort-Object)
    if ($times.Count) {
      $medians[$mode] = $times[[int][math]::Floor($times.Count / 2)]
      Write-Host ("        {0}: median {1:N0} ms of {2} (min {3:N0}, max {4:N0})" -f $mode, $medians[$mode], $times.Count, $times[0], $times[-1])
    }
    Quit-App
  }
  if ($medians.Count -eq 3) {
    $baseline = ($medians.off + $medians.'off-again') / 2
    Write-Host ("        with filtering against without: {0:+0.0;-0.0}%" -f (100 * ($medians.on - $baseline) / $baseline))
    Check "the site is not 5% slower with filtering" ($medians.on -lt $baseline * 1.05)
  }
} finally {
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  $env:INKR_FILTER_LISTS = $null
  $env:INKR_NO_FILTER = $null
}
Finish
