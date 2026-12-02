# What content filtering costs (P6 6.2): the load time of a page with 300 subresources, with no
# request looked at (INKR_NO_FILTER) and with every one matched against a large generated list (or
# against the files in INKR_PERF_LISTS, if set). Nothing is downloaded. Needs a *release* build with
# the test hook and no other Inkr running:
#
#   cargo build --release --features app/test-hook
#   powershell -ExecutionPolicy Bypass -File scripts\run-hidden.ps1 filter-perf
$Repo = Split-Path -Parent $PSScriptRoot
. (Join-Path $PSScriptRoot "smoke-lib.ps1")
$exe = Join-Path $Repo "target\release\inkr.exe"

$port = 8938
$serverLog = Join-Path $OutDir "filter-perf-server.log"
Set-Content -Path $serverLog -Value "" -Encoding ascii
$server = Start-Process powershell -PassThru -WindowStyle Hidden -ArgumentList @(
  "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "`"$(Join-Path $PSScriptRoot 'fixtures\server.ps1')`"",
  "-Port", $port, "-Log", "`"$serverLog`"")
$base = "http://localhost:$port"
Start-Sleep -Seconds 2

# About as many rules as EasyList and EasyPrivacy together, of their common shapes.
$list = Join-Path $OutDir "generated-filters.txt"
if ($env:INKR_PERF_LISTS) {
  $list = $env:INKR_PERF_LISTS
} else {
  $rules = New-Object System.Collections.Generic.List[string]
  foreach ($n in 1..30000) { $rules.Add("||ads$n.example^") }
  foreach ($n in 1..20000) { $rules.Add("/promo$n/banner.") }
  foreach ($n in 1..10000) { $rules.Add("||cdn$n.example^*/track.js`$script,third-party") }
  foreach ($n in 1..20000) { $rules.Add("site$n.example##.ad-$n") }
  [System.IO.File]::WriteAllLines($list, $rules)
}

$loads = if ($env:INKR_PERF_LOADS) { [int]$env:INKR_PERF_LOADS } else { 12 }
function Measure-Run($label, $filtering) {
  $script:profileDir = $null
  if ($filtering) { $env:INKR_FILTER_LISTS = $list; $env:INKR_NO_FILTER = $null }
  else { $env:INKR_FILTER_LISTS = $null; $env:INKR_NO_FILTER = "1" }
  Start-App "filter-perf-$label" $exe
  if ($filtering) { WaitLog "perf filters_(compiled|cache_loaded)" 60 | Out-Null }
  foreach ($i in 1..$loads) {
    $before = LogCount "perf (first_)?page_load"
    Send-Key "go $base/heavy?$label$i"
    $end = (Get-Date).AddSeconds(60)
    while ((LogCount "perf (first_)?page_load") -le $before -and (Get-Date) -lt $end) { Start-Sleep -Milliseconds 200 }
  }
  $times = @([regex]::Matches((ReadLog), "perf page_load ms=([\d.]+)") | ForEach-Object { [double]$_.Groups[1].Value }) | Sort-Object
  $median = $times[[int]($times.Count / 2)]
  "{0}: median {1:N0} ms of {2} loads (min {3:N0}, max {4:N0})" -f $label, $median, $times.Count, $times[0], $times[-1] | Write-Host
  foreach ($line in ((ReadLog) -split "`n" | Where-Object { $_ -match "perf filters_" })) { Write-Host "        $($line.Trim())" }
  Stop-App | Out-Host
  Start-Sleep -Seconds 3
  return $median
}

try {
  $off = Measure-Run "off" $false
  $on = Measure-Run "on" $true
  $off2 = Measure-Run "off-again" $false
  $baseline = ($off + $off2) / 2
  "filtering overhead: {0:N1}% (budget: under 5%)" -f (100 * ($on - $baseline) / $baseline)
} finally {
  try { Invoke-WebRequest "$base/quit" -UseBasicParsing | Out-Null } catch {}
  if (-not $server.HasExited) { Stop-Process -Id $server.Id -Force }
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force }
  $env:INKR_FILTER_LISTS = $null
  $env:INKR_NO_FILTER = $null
}
Finish
